//! A change the device finishes after the acting call has returned is
//! read until it is what was asked for, or for a stated time.
//!
//! `system-popup-action` listed the popups once, 86 ms after the press,
//! read the popup it had pressed still in the list and answered
//! `verified: false`; the same binary, whose one look came 121 ms after
//! the press, answered `verified: true`. A stopped app's process and a
//! dismissed popup leave a moment after the call that asked for it.

use super::a_device_change_is_read_back::{APP, Host, USERS, done, listed, read_back};
use super::a_scope_is_taken_in_turn::machine;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{json, ok, result_of};
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::{Answer, runner};
use super::side_by_side::side_by_side;
use std::time::{Duration, Instant};

/// A shell line that runs `first` on its first `looks` calls and `then`
/// on every later one, counting its calls in `counter`.
pub(super) fn changing_after(counter: &str, looks: u32, first: &str, then: &str) -> String {
    format!(
        "n=$(cat '{counter}' 2>/dev/null || echo 0); echo $((n + 1)) > '{counter}'; \
         if [ \"$n\" -lt {looks} ]; then {first}; else {then}; fi"
    )
}

/// The bound the result says it looked until, from the words `looking
/// until the N s bound`.
fn bound_of(said: &serde_json::Value) -> Duration {
    let why = said["why"].as_str().expect("a reason");
    let seconds = why
        .split("after looking until the ")
        .nth(1)
        .and_then(|rest| rest.strip_suffix(" s bound"))
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or_else(|| panic!("the reason does not end in the bound it looked until: {said}"));
    assert!(seconds > 0, "{said}");
    Duration::from_secs(seconds)
}

/// How long the result says it looked, from `lookedMs`.
pub(super) fn looked_ms(said: &serde_json::Value) -> Duration {
    let ms = said["lookedMs"]
        .as_u64()
        .unwrap_or_else(|| panic!("the result does not say how long it looked: {said}"));
    Duration::from_millis(ms)
}

/// The command looked until the bound it names, says so in `lookedMs`,
/// and took as long as that and not much longer.
pub(super) fn took_the_bound(said: &serde_json::Value, took: Duration) {
    let (bound, looked) = (bound_of(said), looked_ms(said));
    assert!(
        looked >= bound && looked <= took,
        "it says it looked for {looked:?} until the {bound:?} bound and returned after {took:?}: {said}"
    );
    assert!(
        took < bound + Duration::from_secs(20),
        "it names the {bound:?} bound and returned after {took:?}: {said}"
    );
}

pub(super) fn popups(listed: &[(&str, &str)]) -> Answer {
    let popups: Vec<serde_json::Value> = listed
        .iter()
        .map(|(id, title)| {
            serde_json::json!({
                "id": id, "type": "alert", "source": "springboard", "title": title,
                "buttons": [{ "id": "allow", "label": "Allow", "role": "default" }],
            })
        })
        .collect();
    json(serde_json::json!({ "popups": popups }))
}

#[test]
fn a_popup_still_listed_at_the_first_look_is_looked_for_again() {
    let m = machine("popup-leaving");
    // on iOS the first look that reads it gone is the last
    let args = [
        "system-popup-action",
        "popup-1",
        "allow",
        "--platform",
        "ios",
    ];
    let camera = [("popup-1", "Allow camera?")];
    let (port, asked) = runner(
        &[
            ("/system-popups", popups(&camera)),
            ("/system-popups", popups(&camera)),
            ("/system-popups", popups(&[])),
        ],
        ok(),
    );
    let said = result_of(&m, &args, port);
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    assert_eq!(said["after"], serde_json::json!({ "popups": [] }), "{said}");
    let asked = asked.methods();
    let pressed = asked
        .iter()
        .position(|a| a == "POST /system-popup-action")
        .unwrap_or_else(|| panic!("the button was not pressed: {asked:?}"));
    let after = asked[pressed..]
        .iter()
        .filter(|a| *a == "GET /system-popups")
        .count();
    assert_eq!(after, 2, "looks after the press: {asked:?}");
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn a_popup_that_never_leaves_is_said_with_how_long_it_was_looked_for() {
    let m = machine("popup-staying");
    let args = ["system-popup-action", "popup-1", "allow"];
    let (port, asked) = runner(
        &[("/system-popups", popups(&[("popup-1", "Allow camera?")]))],
        ok(),
    );
    let began = Instant::now();
    let said = result_of(&m, &args, port);
    let took = began.elapsed();
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["verified"], false, "{said}");
    let why = said["why"].as_str().expect("a reason");
    assert!(
        why.contains("\"Allow camera?\" is still listed"),
        "the reason does not say what was last read: {said}"
    );
    took_the_bound(&said, took);
    let looks = asked
        .methods()
        .iter()
        .filter(|a| *a == "GET /system-popups")
        .count();
    assert!(looks > 2, "it looked once after the press: {looks} lists");
    std::fs::remove_dir_all(&m).unwrap();
}

fn emulator_stopping(tag: &str, looks_alive: u32) -> (Host, serde_json::Value, Duration) {
    let host = Host::new(tag);
    let pidof = changing_after(
        &host.at("looks"),
        looks_alive,
        "echo 4242; exit 0",
        "exit 1",
    );
    host.adb(&format!("{}\n*pidof*) {pidof};;\n{USERS}", listed()));
    let began = Instant::now();
    let said = done(
        &host,
        &["sim", "terminate", "--device", EMULATOR, "--app", APP],
    );
    (host, said, began.elapsed())
}

fn simulator_stopping(tag: &str, looks_alive: u32) -> (Host, serde_json::Value, Duration) {
    let host = Host::new(tag);
    let job = format!("UIKitApplication:{APP}[ab12][rb-legacy]");
    let launchctl = changing_after(
        &host.at("looks"),
        looks_alive,
        &format!("printf '%s\\t0\\t%s\\n' 4242 '{job}'; exit 0"),
        &format!("printf '%s\\t0\\t%s\\n' - '{job}'; exit 0"),
    );
    host.xcrun(&format!(
        "simctl\\ spawn*launchctl\\ list*) {launchctl};;\n{}",
        simulator(&host)
    ));
    let began = Instant::now();
    let said = done(
        &host,
        &["sim", "terminate", "--device", SIMULATOR, "--app", APP],
    );
    (host, said, began.elapsed())
}

pub(super) fn count(asked: &[String], part: &str) -> usize {
    asked.iter().filter(|l| l.contains(part)).count()
}

#[test]
fn a_process_still_listed_at_the_first_look_is_looked_for_again() {
    let (host, said, _) = emulator_stopping("stopping", 1);
    read_back(&said, Ok(()));
    assert_eq!(count(&host.asked(), "pidof"), 2, "{:?}", host.asked());

    let (host, said, _) = simulator_stopping("sim-stopping", 1);
    read_back(&said, Ok(()));
    let asked = host.asked_xcrun();
    assert_eq!(count(&asked, "launchctl list"), 2, "{asked:?}");
}

#[test]
fn a_process_that_never_leaves_is_said_with_how_long_it_was_looked_for() {
    side_by_side(
        &[never_leaves_an_emulator as fn(), never_leaves_a_simulator],
        |stop| stop(),
    );
}

fn never_leaves_an_emulator() {
    let (host, said, took) = emulator_stopping("running-on", u32::MAX);
    read_back(&said, Err("still has a process"));
    took_the_bound(&said, took);
    assert!(count(&host.asked(), "pidof") > 1, "{:?}", host.asked());
}

fn never_leaves_a_simulator() {
    let (host, said, took) = simulator_stopping("sim-running-on", u32::MAX);
    read_back(&said, Err("still has a process"));
    took_the_bound(&said, took);
    let asked = host.asked_xcrun();
    assert!(count(&asked, "launchctl list") > 1, "{asked:?}");
}

/// The calls after the first one that has `act` in it which have `read`.
pub(super) fn looks_after(asked: &[String], act: &str, read: &str) -> usize {
    let acted = asked
        .iter()
        .position(|l| l.contains(act))
        .unwrap_or_else(|| panic!("`{act}` was never asked: {asked:?}"));
    count(&asked[acted..], read)
}

#[test]
fn an_app_resumed_a_moment_after_its_start_is_read_again() {
    let resumed = |package: &str| {
        format!(
            "echo '    ResumedActivity: ActivityRecord{{27c287f u0 {package}/.Main t12}}'; exit 0"
        )
    };
    let started = format!(
        "*resolve-activity*) echo '{APP}/.Main'; exit 0;;\n\
         *am\\ start*) echo 'Status: ok'; echo 'LaunchState: COLD'; \
         echo 'Activity: {APP}/.Main'; echo 'TotalTime: 100'; echo 'WaitTime: 120'; \
         echo 'Complete'; exit 0;;"
    );
    let launch = ["sim", "launch", "--device", EMULATOR, "--app", APP];

    let host = Host::new("launch-arriving");
    let front = changing_after(
        &host.at("looks"),
        4,
        &resumed("com.example.launcher"),
        &resumed(APP),
    );
    host.adb(&format!(
        "{started}\n*dumpsys\\ activity\\ activities*) {front};;\n{USERS}\n{}",
        listed()
    ));
    let said = done(&host, &launch);
    read_back(&said, Ok(()));
    let asked = host.asked();
    assert!(
        looks_after(&asked, "am start", "dumpsys activity activities") > 1,
        "the resumed app was read once after the start: {asked:?}"
    );

    let host = Host::new("launch-not-arriving");
    host.adb(&format!(
        "{started}\n*dumpsys\\ activity\\ activities*) {};;\n*pidof*) echo 4242; exit 0;;\n\
         {USERS}\n{}",
        resumed("com.example.launcher"),
        listed()
    ));
    let began = Instant::now();
    let said = done(&host, &launch);
    // after a draw another app resumed for 2 s ends the looking, and whose
    // task it runs in is not read
    read_back(&said, Err("com.example.launcher is resumed"));
    assert_eq!(said["readOutcome"], "unread", "{said}");
    assert!(
        began.elapsed() >= Duration::from_secs(2),
        "it answered before the 2 s: {said}"
    );
}
