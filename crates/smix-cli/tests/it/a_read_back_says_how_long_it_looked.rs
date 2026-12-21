//! A read back made again until it has an answer says how long it looked,
//! in `lookedMs`, whichever way the looking ended: what was asked was
//! read, the same other thing was read at two looks in a row, or the bound
//! passed. The sentence in `why` names the bound and not the time, so it
//! is the same however long the reads took. A read back made once has no
//! `lookedMs`.

use super::a_device_change_is_read_back::Host;
use super::a_later_look_reads_what_a_command_set::{changed, emulator_settings, looks_after};
use super::a_read_back_looks_until_the_bound::{looked_ms, popups, took_the_bound};
use super::a_scope_is_taken_in_turn::machine;
use super::an_act_is_read_back::{ok, result_of, window};
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::{Answer, runner};
use std::time::{Duration, Instant};

const PRESS: [&str; 3] = ["system-popup-action", "popup-1", "allow"];
const CAMERA: [(&str, &str); 1] = [("popup-1", "Allow camera?")];

#[test]
fn what_was_asked_read_at_a_later_look_says_how_long_it_looked() {
    let m = machine("looked-answered");
    let (port, _) = runner(
        &[
            ("/system-popups", popups(&CAMERA)),
            ("/system-popups", popups(&CAMERA)),
            ("/system-popups", popups(&[])),
        ],
        ok(),
    );
    let began = Instant::now();
    let said = result_of(&m, &PRESS, port);
    let took = began.elapsed();
    assert_eq!(said["verified"], true, "{said}");
    let looked = looked_ms(&said);
    // two looks after the press, and the rest between them
    assert!(
        looked >= Duration::from_millis(100) && looked <= took,
        "it says it looked for {looked:?} and returned after {took:?}: {said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn the_same_other_setting_at_two_looks_says_how_long_it_looked() {
    let host = Host::new("looked-settled");
    host.adb(&emulator_settings(
        &host,
        0,
        "system.font_scale=1.0",
        "system.font_scale=1.15",
    ));
    let (said, took) = changed(
        &host,
        &["sim", "settings", "--device", EMULATOR, "text-size=1.3"],
    );
    let asked = host.asked();
    assert_eq!(
        looks_after(&asked, "settings put system font_scale", "settings list"),
        2,
        "{asked:?}"
    );
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["readOutcome"], "differs", "{said}");
    assert_eq!(
        said["why"],
        "text-size was set to 1.3 and reads 1.15, and read the same at two looks in a row"
    );
    let looked = looked_ms(&said);
    assert!(
        looked >= Duration::from_millis(100) && looked <= took,
        "it says it looked for {looked:?} and returned after {took:?}: {said}"
    );
}

#[test]
fn a_popup_still_listed_at_the_bound_names_the_bound_and_says_the_time_apart() {
    let m = machine("looked-bound");
    let (port, _) = runner(&[("/system-popups", popups(&CAMERA))], ok());
    let began = Instant::now();
    let said = result_of(&m, &PRESS, port);
    let took = began.elapsed();
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["why"],
        "a popup titled \"Allow camera?\" is still listed after popup-1 was pressed, after \
         looking until the 3 s bound",
    );
    took_the_bound(&said, took);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn a_read_back_made_once_says_no_time() {
    let m = machine("looked-once");
    let args = ["window-size", "1024x768", "--platform", "android"];
    let (port, _) = runner(&[("/window-size", window(true, 1024, 768))], ok());
    let said = result_of(&m, &args, port);
    // a result, read back and verified, and with no time
    assert_eq!(said["verified"], true, "{said}");
    assert!(said.get("lookedMs").is_none(), "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// `sim launch` on Android with a runner up waits until the runner's
/// window list has the app, and says how long it waited.
#[test]
fn a_launch_read_through_a_runner_s_window_list_says_how_long_it_looked() {
    use super::a_device_change_is_read_back::APP;
    use super::a_failure_says_whose_it_is::emulator_with_a_notification;
    use super::a_recorded_runner_that_does_not_answer_is_said::{finished, recorded_on};
    let host = Host::new("looked-launch");
    host.adb(&format!(
        "*resolve-activity*) echo '{APP}/.Main'; exit 0;;\n\
         *am\\ start*) echo 'Status: ok'; echo 'Activity: {APP}/.Main'; echo 'Complete'; exit 0;;\n\
         *dumpsys\\ activity*) echo '    ResumedActivity: ActivityRecord{{27c u0 {APP}/.Main t12}}'; \
         exit 0;;\n{}\n{}",
        super::a_device_change_is_read_back::USERS,
        emulator_with_a_notification(&host)
    ));
    let windows = format!(
        r#"{{"ok":true,"windows":[{{"package":"{APP}","type":1,"rootReadable":true,"focused":true}}]}}"#
    );
    let (port, _) = runner(&[("/windows", Answer::new("200 OK", windows))], ok());
    recorded_on(&host, EMULATOR, "androidRunner", port);
    let said = finished(
        &host,
        &["sim", "launch", "--device", EMULATOR, "--app", APP],
    );
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["lookedMs"].is_u64(), "{said}");
}

/// Whether `said` is a result that says how long its read-back looked: one
/// of a verb whose read-back reads the device again until an answer, on a
/// kind of device where it does. press-key reads again only for a key that
/// asks the focus to move, where the focus was read after it.
pub(super) fn looks_again(said: &serde_json::Value) -> bool {
    let android = matches!(
        said["device"]["kind"].as_str(),
        Some("emulator" | "physical-android")
    );
    match said["verb"].as_str().unwrap_or_default() {
        "runner cycle"
        | "sim terminate"
        | "sim launch"
        | "sim locale"
        | "sim accessibility"
        | "sim settings"
        | "sim notification tap"
        | "system-popup-action" => true,
        "runner down" => android,
        "sim orientation" => !android,
        "press-key" => said["after"].get("focused").is_some(),
        _ => false,
    }
}

/// What a result's `lookedMs` is checked against.
#[derive(Clone, Copy)]
pub(super) enum Looked<'a> {
    /// There exactly where the verb's read-back reads again.
    ByVerb,
    /// A read that fails by construction ended the looking: no `lookedMs`,
    /// and `why` is this sentence whole, a tool's run time in it written
    /// `(…ms)`.
    FailedRead(&'a str),
}

/// The names of `said`'s fields, sorted, without `lookedMs`, having
/// asserted it is there exactly where the verb's read-back reads again.
pub(super) fn result_keys(said: &serde_json::Value) -> Vec<&str> {
    result_keys_as(said, Looked::ByVerb)
}

/// [`result_keys`], with `lookedMs` checked as `looked` says.
pub(super) fn result_keys_as<'a>(said: &'a serde_json::Value, looked: Looked) -> Vec<&'a str> {
    let mut keys: Vec<&str> = said
        .as_object()
        .expect("checked")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    let looks = match looked {
        Looked::ByVerb => looks_again(said),
        Looked::FailedRead(why) => {
            let said_why = said["why"].as_str().map(without_run_time);
            assert_eq!(
                said_why.as_deref(),
                Some(why),
                "a failed read says why: {said}"
            );
            false
        }
    };
    looked_aside(said, &mut keys, looks);
    // which results carry it is held by the_read_once_table_names_what_can_undo_it
    if let Some(once) = said.get("readOnce") {
        assert_eq!(once, true, "readOnce is there only as true: {said}");
        assert_eq!(
            said["verified"], true,
            "readOnce beside verified: false: {said}"
        );
        keys.retain(|key| *key != "readOnce");
    }
    keys
}

/// `keys` of a result without `lookedMs`, having asserted that it is there,
/// as whole milliseconds, exactly when `looked` says the verb looks again.
fn looked_aside(said: &serde_json::Value, keys: &mut Vec<&str>, looked: bool) {
    match said.get("lookedMs") {
        Some(ms) => assert!(
            looked && ms.is_u64(),
            "lookedMs where the read-back reads once, or not whole milliseconds: {said}"
        ),
        None => assert!(
            !looked,
            "no lookedMs where the read-back reads again: {said}"
        ),
    }
    keys.retain(|key| *key != "lookedMs");
}

/// `why` with each `(<n>ms)` a tool's run took written `(…ms)`.
fn without_run_time(why: &str) -> String {
    let mut out = String::new();
    let mut rest = why;
    while let Some(at) = rest.find('(') {
        let (head, tail) = rest.split_at(at);
        out.push_str(head);
        let digits = tail[1..].chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && tail[1 + digits..].starts_with("ms)") {
            out.push_str("(…ms)");
            rest = &tail[1 + digits + 3..];
        } else {
            out.push('(');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}
