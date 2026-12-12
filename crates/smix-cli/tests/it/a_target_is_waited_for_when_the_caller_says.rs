//! A command that has to find what it acts on looks for it for the usual
//! bound, or for as long as its caller says with `--timeout-ms`, 0 being one
//! look. `find` answers what one look read and refuses `--timeout-ms` by name.
//!
//! `sim notification tap` one second after `sim push` read the list once,
//! before the notification had reached it, and exited 1 with "it has none";
//! the same pair 2.3 s apart passed.

use super::a_json_answer_is_one_object::object;
use super::a_later_look_reads_the_change::{NOTIFICATION_TAP, notification_on_android};
use super::a_push_or_an_opened_notification_is_read_back::TAP;
use super::a_read_back_looks_until_the_bound::popups;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{android_runner, android_screen, button, ok, result_of};
use super::plain_runner::runner;
use serde_json::{Value, json};

const PRESS: &str = "POST /system-popup-action";
const REFUSED: &str = "find looks once and takes no --timeout-ms; to wait for an element use \
                       `smix wait-for <selector> --timeout-ms <ms>`";

/// `system-popup-action popup-1 allow` and `extra`, on a runner that lists
/// the popup from its third list on and no more after that: the result,
/// and how often the list was read before the press.
fn popup_action(tag: &str, extra: &[&str]) -> (Value, usize) {
    let m = machine(tag);
    let camera = [("popup-1", "Allow camera?")];
    let (port, asked) = runner(
        &[
            ("/system-popups", popups(&[])),
            ("/system-popups", popups(&[])),
            ("/system-popups", popups(&camera)),
            ("/system-popups", popups(&[])),
        ],
        ok(),
    );
    let args = [&["system-popup-action", "popup-1", "allow"], extra].concat();
    let said = result_of(&m, &args, port);
    let asked = asked.methods();
    let pressed = asked
        .iter()
        .position(|a| a == PRESS)
        .unwrap_or_else(|| panic!("the button was not pressed: {asked:?}"));
    let before = asked[..pressed]
        .iter()
        .filter(|a| *a == "GET /system-popups")
        .count();
    std::fs::remove_dir_all(&m).unwrap();
    (said, before)
}

#[test]
fn a_popup_action_without_a_timeout_is_waited_for() {
    let (said, before) = popup_action("popup-default", &[]);
    assert_eq!(
        before, 3,
        "the list was to be asked 3 times before the press: {said}"
    );
    assert_eq!(said["verified"], true, "{said}");
}

#[test]
fn a_popup_action_with_a_timeout_of_0_reads_the_list_once() {
    let (said, before) = popup_action("popup-once", &["--timeout-ms", "0"]);
    assert_eq!(
        before, 1,
        "the list was to be asked 1 time before the press: {said}"
    );
}

#[test]
fn a_popup_action_with_a_timeout_reads_the_list_until_the_popup_is_in_it() {
    let (said, before) = popup_action("popup-waited", &["--timeout-ms", "1000"]);
    assert_eq!(
        before, 3,
        "the list was to be asked 3 times before the press: {said}"
    );
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(said["before"]["popups"], json!(["popup-1"]), "{said}");
}

/// The app's notification reaches the list at the third read; the app is
/// in front once it is opened.
fn notification(
    absent_looks: u32,
) -> (
    super::a_device_change_is_read_back::Host,
    u16,
    super::plain_runner::Asked,
) {
    let front = format!(
        "echo '    ResumedActivity: ActivityRecord{{27c287f u0 {}/.Main t12}}'; exit 0",
        super::a_device_change_is_read_back::APP
    );
    notification_on_android(&front, absent_looks)
}

/// How often the list was read, by the count the fake adb keeps in `at`;
/// none when it was never read that way.
fn reads(host: &super::a_device_change_is_read_back::Host, at: &str) -> u32 {
    std::fs::read_to_string(host.at(at)).map_or(0, |n| n.trim().parse().expect("a count"))
}

/// `sim notification tap` and `extra` with `--json` on the emulator below:
/// its output, how often the list was read before the touch, how many of
/// those reads came after one had found the notification, and how often
/// the runner was asked to touch.
fn notification_tap(extra: &[&str]) -> (std::process::Output, u32, u32, usize) {
    let (host, port, asked) = notification(2);
    let port = port.to_string();
    let line = [
        &NOTIFICATION_TAP[..],
        &["--runner-port", &port],
        extra,
        &["--json"],
    ]
    .concat();
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let taps = asked.methods().iter().filter(|m| *m == TAP).count();
    (out, reads(&host, "before"), reads(&host, "again"), taps)
}

#[test]
fn a_notification_tap_with_a_timeout_of_0_reads_the_list_once() {
    let (out, reads, again, taps) = notification_tap(&["--timeout-ms", "0"]);
    assert_eq!(reads, 1, "the list was to be asked 1 time: {}", text(&out));
    assert_eq!(again, 0, "{}", text(&out));
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "sim notification tap");
    let message = said["message"].as_str().expect("a message");
    assert!(message.ends_with("it has none"), "{said}");
    assert_eq!(taps, 0, "{said}");
}

#[test]
fn a_notification_tap_without_a_timeout_is_waited_for() {
    opened_at_the_third_read(&[]);
}

#[test]
fn a_notification_tap_with_a_timeout_reads_the_list_until_the_notification_is_in_it() {
    opened_at_the_third_read(&["--timeout-ms", "1000"]);
}

/// `sim notification tap` and `extra` opens a notification that reaches the
/// list at the third read, with one touch.
fn opened_at_the_third_read(extra: &[&str]) {
    let (out, reads, again, taps) = notification_tap(extra);
    assert_eq!(
        reads,
        3,
        "the list was to be asked 3 times before the touch: {}",
        text(&out)
    );
    // the read that found it is the last before the touch
    assert_eq!(again, 0, "{}", text(&out));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "sim notification tap");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(taps, 1, "{said}");
}

/// `find` with `words` on an Android runner: its output, and every request
/// the runner got.
fn find(tag: &str, words: &[&str]) -> (std::process::Output, Vec<String>) {
    let m = machine(tag);
    let (port, asked) = android_runner(&[("/tree", android_screen(json!([button()])))]);
    let port = port.to_string();
    let line = [
        &["find"],
        words,
        &["--platform", "android", "--runner-port", &port, "--json"],
    ]
    .concat();
    let out = smix(&m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    std::fs::remove_dir_all(&m).unwrap();
    (out, asked.methods())
}

/// `find` with `words` exits 2 with the sentence naming `wait-for`, on
/// stderr and in the JSON object, and asks the runner nothing.
fn refused(words: &[&str]) {
    let (out, asked) = find("find-timeout", words);
    assert_eq!(out.status.code(), Some(2), "{words:?}: {}", text(&out));
    let said = object(&out, &format!("smix find {}", words.join(" ")));
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["message"], REFUSED, "{said}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.trim(), format!("error: {REFUSED}"));
    assert_eq!(asked.len(), 0, "the runner was asked: {asked:?}");
}

/// A number, a value that is not one, and no value after the selector are
/// each refused with the same sentence, not a parse error.
#[test]
fn find_refuses_a_timeout_by_naming_wait_for_and_asks_nothing() {
    let spellings: [&[&str]; 3] = [
        &["id:fixture-submit", "--timeout-ms", "1"],
        &["id:fixture-submit", "--timeout-ms", "5s"],
        &["id:fixture-submit", "--timeout-ms"],
    ];
    let mut refused_lines = 0;
    for words in spellings {
        refused(words);
        refused_lines += 1;
    }
    assert_eq!(refused_lines, 3);
}

/// The flag before the selector takes the selector as its value; the line
/// is still refused by name, not searched with nothing or a parse error.
#[test]
fn find_refuses_a_timeout_that_took_the_selector_as_its_value() {
    refused(&["--timeout-ms", "id:fixture-submit"]);
}

#[test]
fn find_refuses_a_timeout_with_no_value_and_no_selector() {
    refused(&["--timeout-ms"]);
}

#[test]
fn find_refuses_a_timeout_that_is_not_a_number_and_no_selector() {
    refused(&["--timeout-ms", "5s"]);
}

#[test]
fn find_refuses_a_timeout_before_the_selector() {
    refused(&["--timeout-ms", "5s", "id:fixture-submit"]);
}

/// With neither a selector nor `--timeout-ms`, clap still asks for the
/// selector by name, now that it is optional beside the flag.
#[test]
fn find_with_no_selector_and_no_timeout_asks_for_the_selector() {
    let (out, asked) = find("find-nothing", &[]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("<SELECTOR>"), "{stderr}");
    assert_eq!(asked.len(), 0, "the runner was asked: {asked:?}");
}

#[test]
fn find_without_a_timeout_reads_the_screen_once() {
    let (out, asked) = find("find-once", &["id:fixture-submit"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "smix find");
    assert_eq!(said["exists"], false, "{said}");
    let trees = asked.iter().filter(|a| *a == "GET /tree").count();
    assert_eq!(trees, 1, "the screen was to be read 1 time: {asked:?}");
}
