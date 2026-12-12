//! A device can show what was asked for at one look and take it back: an
//! app that is listed as running and crashes at launch, an activity that
//! is resumed and hands over to another, a field whose app writes its old
//! value back after the keys went in. A launch and an opened notification
//! are `verified: true` only when the app was read at every look for half
//! a second on end, and a fill only when two looks in a row read the text
//! typed.

use super::a_device_change_is_read_back::{APP, Host, done, listed, read_back};
use super::a_later_look_reads_the_change::tapped_on_android;
use super::a_read_back_looks_until_the_bound::{changing_after, count, looks_after};
use super::a_scope_is_taken_in_turn::machine;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{ok, result_of};
use super::an_act_is_read_from_the_tree::field;
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::runner;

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

const FILL: [&str; 6] = ["fill", "text:Email", "--text", "ada", "--platform", "ios"];

/// Five reads of the start of the text, more than the fill makes before
/// it types and text still on its way in at every look after it, and then
/// `then`.
fn arriving(then: &[&str]) -> Vec<(&'static str, super::plain_runner::Answer)> {
    ["ad"; 5]
        .iter()
        .chain(then)
        .map(|value| ("/tree", field(serde_json::json!({ "value": value }))))
        .chain([super::a_fill_answers_once_the_field_has_settled::tap_lands_on_email()])
        .collect()
}

#[test]
fn a_field_that_reads_the_text_typed_once_and_then_other_text_is_not_verified() {
    let m = machine("fill-written-back");
    let (port, asked) = runner(&arriving(&["ada", "ADA"]), ok());
    let said = result_of(&m, &FILL, port);
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["why"],
        "the field reads back 3 characters that are not the 3 typed, and read the same at two \
         looks in a row",
        "{said}"
    );
    let asked = asked.methods();
    // the five on their way, the text typed once, the other text twice
    assert_eq!(count(&asked, "GET /tree"), 8, "{asked:?}");
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn a_field_that_keeps_the_text_typed_is_verified_at_the_second_look_that_reads_it() {
    let m = machine("fill-kept");
    let (port, asked) = runner(&arriving(&["ada"]), ok());
    let said = result_of(&m, &FILL, port);
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    let asked = asked.methods();
    assert_eq!(count(&asked, "GET /tree"), 7, "{asked:?}");
    assert!(
        looks_after(&asked, "POST /fill", "GET /tree") >= 2,
        "{asked:?}"
    );
    std::fs::remove_dir_all(&m).unwrap();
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
    assert_eq!(
        said["why"],
        format!(
            "{APP} had a process on {SIMULATOR} (the simulator's launchd) {DID_NOT_STAY} it has \
             none"
        ),
        "{said}"
    );
    assert!(said["after"].is_null(), "{said}");
}

#[test]
fn an_app_that_stays_listed_as_running_is_a_verified_launch() {
    let host = Host::new("sim-launch-staying");
    let began = std::time::Instant::now();
    let said = launched_on_a_simulator(&host, &job("4242"));
    held_since(began, &said);
    read_back(&said, Ok(()));
    let asked = host.asked_xcrun();
    let looks = count(&asked, "launchctl list");
    assert!(stayed(looks), "{looks} looks: {asked:?}");
}

fn resumed(package: &str) -> String {
    format!("echo '    ResumedActivity: ActivityRecord{{27c287f u0 {package}/.Main t12}}'; exit 0")
}

/// `sim launch` on an emulator with no runner up, whose `dumpsys activity`
/// answers with `front`.
fn launched_on_an_emulator(host: &Host, front: &str) -> serde_json::Value {
    host.adb(&format!(
        "*resolve-activity*) echo '{APP}/.Main'; exit 0;;\n\
         *am\\ start*) echo 'Status: ok'; echo 'LaunchState: COLD'; \
         echo 'Activity: {APP}/.Main'; echo 'TotalTime: 100'; echo 'WaitTime: 120'; \
         echo 'Complete'; exit 0;;\n\
         *dumpsys\\ activity\\ activities*) {front};;\n{}",
        listed()
    ));
    done(host, &["sim", "launch", "--device", EMULATOR, "--app", APP])
}

#[test]
fn an_app_resumed_once_that_hands_over_to_another_is_not_a_verified_launch() {
    let host = Host::new("launch-handing-over");
    let other = "com.example.other";
    let front = changing_after(&host.at("looks"), 1, &resumed(APP), &resumed(other));
    let said = launched_on_an_emulator(&host, &front);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["why"],
        format!(
            "adb dumpsys activity said {APP} was resumed {DID_NOT_STAY} {other} is resumed (no \
             runner is up for the device, so its window list was not read)"
        ),
        "{said}"
    );
}

#[test]
fn an_app_that_stays_resumed_is_a_verified_launch() {
    let host = Host::new("launch-staying");
    let began = std::time::Instant::now();
    let said = launched_on_an_emulator(&host, &resumed(APP));
    held_since(began, &said);
    read_back(&said, Ok(()));
    let asked = host.asked();
    let looks = looks_after(&asked, "am start", "dumpsys activity activities");
    assert!(stayed(looks), "{looks} looks: {asked:?}");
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
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["after"]["front"], OTHER, "{said}");
}

#[test]
fn an_app_in_front_once_after_its_notification_was_touched_is_not_verified() {
    let other = OTHER;
    let said = in_front_and_then_not(1);
    assert_eq!(said["ok"], true, "{said}");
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
