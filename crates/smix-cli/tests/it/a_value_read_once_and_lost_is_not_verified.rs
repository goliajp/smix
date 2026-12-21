//! A device can show what was asked for at one look and take it back: an
//! app that is listed as running and crashes at launch, an activity that
//! is resumed and hands over to another. A launch and an opened notification
//! are `verified: true` only when the app was read at every look for half
//! a second on end.

use super::a_device_change_is_read_back::{APP, Host, USERS, done, listed, read_back};
use super::a_later_look_reads_the_change::tapped_on_android;
use super::a_read_back_looks_until_the_bound::{changing_after, count, looks_after};
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::every_command_answers_in_json::EMULATOR;

/// How a state that was read once and lost is said to have ended.
const DID_NOT_STAY: &str =
    "and it did not stay so for 0.5 s on end (once in the 3 s it was looked for):";

/// The looks at a state that stays: the first, and one every tenth of a
/// second and the time a look takes until half a second has passed. Six
/// when a look takes no time, fewer the longer the stand-in takes to answer.
fn stayed(looks: usize) -> bool {
    (2..=6).contains(&looks)
}

/// A command that answers that a state stayed has looked for the half
/// second: the count of looks alone is also met by two looks in a row.
pub(super) fn held_since(began: std::time::Instant, said: &serde_json::Value) {
    let took = began.elapsed();
    assert!(
        took >= smix_sdk::looked::STAYS,
        "it answered after {took:?}: {said}"
    );
}

fn job(pid: &str) -> String {
    format!("printf '%s\\t0\\t%s\\n' {pid} 'UIKitApplication:{APP}[ab12][rb-legacy]'; exit 0")
}

/// `sim launch` on a simulator whose launchd answers with `launchctl`.
fn launched_on_a_simulator(host: &Host, launchctl: &str) -> serde_json::Value {
    host.xcrun(&format!(
        "simctl\\ launch*) echo '{APP}: 4242'; exit 0;;\n\
         simctl\\ spawn*launchctl\\ list*) {launchctl};;\n{}",
        simulator(host)
    ));
    done(
        host,
        &["sim", "launch", "--device", SIMULATOR, "--app", APP],
    )
}

#[test]
fn an_app_listed_as_running_once_and_then_gone_is_not_a_verified_launch() {
    let host = Host::new("sim-launch-crashing");
    let launchctl = changing_after(&host.at("looks"), 1, &job("4242"), &job("-"));
    let said = launched_on_a_simulator(&host, &launchctl);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["readOutcome"], "differs", "{said}");
    assert_eq!(
        said["why"],
        format!("{APP} has no process on {SIMULATOR} (the simulator's launchd)"),
        "{said}"
    );
    assert_eq!(
        said["after"],
        serde_json::json!({ "readThrough": ["the simulator's launchd"] }),
        "{said}"
    );
}

/// A process is not the front: with no runner to ask, a launch whose
/// process stayed is not verified, and says what was read of it.
#[test]
fn an_app_that_stays_listed_as_running_with_no_runner_is_an_unread_launch() {
    let host = Host::new("sim-launch-staying");
    let began = std::time::Instant::now();
    let said = launched_on_a_simulator(&host, &job("4242"));
    held_since(began, &said);
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["readOutcome"], "unread", "{said}");
    read_back(
        &said,
        Err("whether it is in front was not read: no runner is up for the device"),
    );
    assert_eq!(said["after"]["running"], APP, "{said}");
    let asked = host.asked_xcrun();
    // the looks until it stayed, and one more after the reads
    let looks = count(&asked, "launchctl list");
    assert!(stayed(looks - 1), "{looks} looks: {asked:?}");
}

const RUNS: &str = "echo 4242; exit 0";
const HAS_NONE: &str = "exit 1";

fn resumed(package: &str) -> String {
    format!("echo '    ResumedActivity: ActivityRecord{{27c287f u0 {package}/.Main t12}}'; exit 0")
}

/// `sim launch` on an emulator with no runner up, whose `dumpsys activity`
/// answers with `front` and whose `pidof` answers with `pidof`.
fn launched_on_an_emulator(host: &Host, front: &str, pidof: &str) -> serde_json::Value {
    host.adb(&format!(
        "*resolve-activity*) echo '{APP}/.Main'; exit 0;;\n\
         *am\\ start*) echo 'Status: ok'; echo 'LaunchState: COLD'; \
         echo 'Activity: {APP}/.Main'; echo 'TotalTime: 100'; echo 'WaitTime: 120'; \
         echo 'Complete'; exit 0;;\n\
         *pidof*) {pidof};;\n\
         *dumpsys\\ activity\\ activities*) {front};;\n{USERS}\n{}",
        listed()
    ));
    done(host, &["sim", "launch", "--device", EMULATOR, "--app", APP])
}

/// Another app resumed after the launch may be the app's own permission
/// dialog or another app's screen; which task it runs in is not read, so
/// the launch is not judged either way.
#[test]
fn an_app_resumed_once_that_hands_over_to_another_is_not_a_verified_launch() {
    let host = Host::new("launch-handing-over");
    let other = "com.example.other";
    let front = changing_after(&host.at("looks"), 1, &resumed(APP), &resumed(other));
    let said = launched_on_an_emulator(&host, &front, RUNS);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["readOutcome"], "unread", "{said}");
    read_back(
        &said,
        Err(&format!(
            "{other} is resumed; whether it runs in a task of {APP}"
        )),
    );
    assert_eq!(said["after"]["front"], other, "{said}");
}

/// The launcher in front of an app that crashed reads as it does over one
/// that was left: unread, and no process is read to tell them apart.
#[test]
fn an_app_that_left_the_front_with_no_process_found_was_not_read_back() {
    let host = Host::new("launch-ending");
    let other = "com.example.launcher";
    let front = changing_after(&host.at("looks"), 1, &resumed(APP), &resumed(other));
    let said = launched_on_an_emulator(&host, &front, HAS_NONE);
    assert_eq!(said["readOutcome"], "unread", "{said}");
    read_back(&said, Err(&format!("{other} is resumed")));
    assert_eq!(count(&host.asked(), "pidof"), 0, "{:?}", host.asked());
}

#[test]
fn an_app_that_stays_resumed_is_a_verified_launch() {
    let host = Host::new("launch-staying");
    let began = std::time::Instant::now();
    let said = launched_on_an_emulator(&host, &resumed(APP), RUNS);
    held_since(began, &said);
    read_back(&said, Ok(()));
    let asked = host.asked();
    // the launch read looks every 50 ms until the half second has passed
    let looks = looks_after(&asked, "am start", "dumpsys activity activities");
    assert!((2..=11).contains(&looks), "{looks} looks: {asked:?}");
}

/// The app in front at the first `looks` looks after its notification was
/// touched and another from then on: what the command said.
fn in_front_and_then_not(looks: u32) -> serde_json::Value {
    let dir = tempfile::tempdir().expect("a directory for the count of looks");
    let counter = dir.path().join("looks").display().to_string();
    let front = changing_after(&counter, looks, &resumed(APP), &resumed(OTHER));
    tapped_on_android(&front).1
}

const OTHER: &str = "com.example.other";

/// Two looks in a row are a tenth of a second apart, not the half second:
/// the command's time cannot say which was waited for here, since opening
/// the shade and touching the row take longer than either.
#[test]
fn an_app_in_front_at_two_looks_in_a_row_and_then_not_is_not_verified() {
    let said = in_front_and_then_not(2);
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["after"]["front"], OTHER, "{said}");
}

#[test]
fn an_app_in_front_once_after_its_notification_was_touched_is_not_verified() {
    let other = OTHER;
    let said = in_front_and_then_not(1);
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["why"],
        format!(
            "the notification was touched and left the shade, and adb dumpsys activity said \
             {APP} was resumed {DID_NOT_STAY} {other} is resumed"
        ),
        "{said}"
    );
    assert_eq!(said["after"]["front"], other, "{said}");
}

#[test]
fn an_app_that_stays_in_front_after_its_notification_was_touched_is_verified() {
    let (host, said, _) = tapped_on_android(&resumed(APP));
    read_back(&said, Ok(()));
    let asked = host.asked();
    let looks = count(&asked, "dumpsys activity");
    assert!(stayed(looks), "{looks} looks: {asked:?}");
}
