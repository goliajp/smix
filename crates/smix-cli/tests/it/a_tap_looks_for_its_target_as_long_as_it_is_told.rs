//! `smix tap --timeout-ms <n>` looks for the element for at most `n` ms,
//! 0 being one look, whatever the selector; without it an element is looked
//! for for the driver's usual wait, an `ocrText:` one included. A tap whose
//! element was not there says how long it looked.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{
    BUTTON, absent, android_runner, android_screen, button, delivered_to, json as answer, result_of,
};
use super::plain_runner::{Answer, Asked};
use serde_json::{Value, json};

pub(super) const TOUCH: &str = "POST /tap-at-norm-coord";
pub(super) const TREE: &str = "GET /tree";
pub(super) const OCR: &str = "POST /find-text-by-ocr";

/// An Android runner that answers `route` `absent` times with `without`,
/// then with `with` from then on, and takes a touch.
fn arriving(route: &'static str, absent: usize, without: Answer, with: Answer) -> (u16, Asked) {
    let mut paths: Vec<(&str, Answer)> = (0..absent).map(|_| (route, without.clone())).collect();
    paths.push((route, with));
    paths.push(("/tap-at-norm-coord", delivered_to(BUTTON, None)));
    // a touch at a point reads the screen until it holds still
    if route != "/tree" {
        paths.push(("/tree", android_screen(json!([button()]))));
    }
    android_runner(&paths)
}

/// The screen without the button, then with it from the third read on.
fn button_at_third_read() -> (u16, Asked) {
    let empty = android_screen(json!([]));
    arriving("/tree", 2, empty, android_screen(json!([button()])))
}

/// Text recognition finds nothing twice, then finds the needle.
fn text_at_third_read() -> (u16, Asked) {
    let found = json!({ "ok": true, "found": true, "frame": [0.4, 0.45, 0.2, 0.05] });
    let none = json!({ "ok": true, "found": false });
    arriving("/find-text-by-ocr", 2, answer(none), answer(found))
}

/// `smix tap <target> --platform android` and `extra` with `--json`
/// against `port`, expected to fail: its object, and its exit code.
pub(super) fn failed_tap(
    tag: &str,
    target: &str,
    extra: &[&str],
    port: u16,
) -> (Value, Option<i32>) {
    let m = machine(tag);
    let port = port.to_string();
    let line = [
        &["tap", target, "--platform", "android"],
        extra,
        &["--runner-port", &port, "--json"],
    ]
    .concat();
    let out = smix(&m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    std::fs::remove_dir_all(&m).unwrap();
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    (
        object(&out, &format!("smix {}", line.join(" "))),
        out.status.code(),
    )
}

/// `smix tap <target> --platform android` and `extra`, expected to pass.
fn tap(tag: &str, target: &str, extra: &[&str], port: u16) -> Value {
    let m = machine(tag);
    let line = [&["tap", target, "--platform", "android"], extra].concat();
    let said = result_of(&m, &line, port);
    std::fs::remove_dir_all(&m).unwrap();
    said
}

pub(super) fn count(asked: &[String], what: &str) -> usize {
    asked.iter().filter(|a| *a == what).count()
}

#[test]
fn a_timeout_of_0_looks_at_the_screen_once_and_fails_on_a_late_element() {
    let (port, asked) = button_at_third_read();
    let target = format!("id:{BUTTON}");
    let (said, _) = failed_tap("tap-once", &target, &["--timeout-ms", "0"], port);
    let asked = asked.methods();
    assert_eq!(
        count(&asked, TREE),
        1,
        "the screen was to be read once: {asked:?}"
    );
    assert_eq!(count(&asked, TOUCH), 0, "{said}");
    assert_eq!(said["code"], "ELEMENT_NOT_FOUND", "{said}");
    assert_eq!(said["lookedOnce"], true, "{said}");
    let message = said["message"].as_str().expect("a message");
    assert!(message.ends_with("(looked once)"), "{said}");
}

#[test]
fn a_timeout_long_enough_taps_an_element_that_comes_at_the_third_look() {
    let (port, asked) = button_at_third_read();
    let target = format!("id:{BUTTON}");
    let said = tap("tap-waited", &target, &["--timeout-ms", "1000"], port);
    let asked = asked.methods();
    let touched = asked
        .iter()
        .position(|a| a == TOUCH)
        .expect("the touch was sent");
    assert!(count(&asked[..touched], TREE) >= 3, "{asked:?}");
    assert_eq!(said["verified"], true, "{said}");
}

#[test]
fn without_a_timeout_an_element_the_tree_resolves_is_still_waited_for() {
    let (port, asked) = button_at_third_read();
    let said = tap("tap-default", &format!("id:{BUTTON}"), &[], port);
    assert_eq!(count(&asked.methods(), TOUCH), 1, "{said}");
    assert_eq!(said["verified"], true, "{said}");
}

/// The bound given is the bound used: an element that never comes ends
/// the tap at about the bound, well before the driver's own wait.
#[test]
fn an_element_that_never_comes_is_looked_for_for_the_bound_given() {
    let (port, _) = android_runner(&[("/tree", android_screen(json!([])))]);
    let (said, _) = failed_tap("tap-bound", "id:nothing", &["--timeout-ms", "400"], port);
    let message = said["message"].as_str().expect("a message");
    assert!(message.ends_with("(looked for up to 400 ms)"), "{said}");
    assert_eq!(said["lookedOnce"], false, "{said}");
    let spent = said["lookedMs"].as_u64().expect("lookedMs");
    assert!(
        (400..3000).contains(&spent),
        "looked for {spent} ms: {said}"
    );
}

#[test]
fn an_ocr_text_tap_with_a_timeout_taps_text_that_comes_at_the_third_look() {
    let (port, asked) = text_at_third_read();
    let said = tap(
        "ocr-waited",
        "ocrText:Continue",
        &["--timeout-ms", "1000"],
        port,
    );
    let asked = asked.methods();
    assert_eq!(count(&asked, OCR), 3, "{asked:?}");
    assert_eq!(count(&asked, TOUCH), 1, "{said}");
}

#[test]
fn an_ocr_text_tap_without_a_timeout_is_looked_for() {
    let (port, asked) = text_at_third_read();
    let said = tap("ocr-default", "ocrText:Continue", &[], port);
    let asked = asked.methods();
    assert_eq!(count(&asked, OCR), 3, "{asked:?}");
    assert_eq!(count(&asked, TOUCH), 1, "{said}");
}

#[test]
fn an_ocr_text_tap_with_a_timeout_of_0_looks_once() {
    let (port, asked) = text_at_third_read();
    let (said, _) = failed_tap("ocr-once", "ocrText:Continue", &["--timeout-ms", "0"], port);
    let asked = asked.methods();
    assert_eq!(count(&asked, OCR), 1, "{asked:?}");
    assert_eq!(count(&asked, TOUCH), 0, "{said}");
    assert_eq!(said["lookedOnce"], true, "{said}");
}

/// An iOS screen holding one button, `btn_go`.
pub(super) fn ios_screen() -> Answer {
    answer(json!({
        "rawType": "application", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0 },
        "children": [{
            "rawType": "button", "role": "button", "identifier": "btn_go",
            "label": "Go", "enabled": true, "selected": false, "hasFocus": false,
            "visible": true,
            "bounds": { "x": 20.0, "y": 100.0, "w": 360.0, "h": 40.0 }, "children": []
        }]
    }))
}

/// The same bound on iOS: an element that never comes is looked for for
/// the bound given, and 0 is one read of the screen.
#[test]
fn on_ios_the_bound_given_is_the_bound_used() {
    let m = machine("tap-ios");
    let mut read = 0;
    for (bound, once, suffix) in [
        ("400", false, "(looked for up to 400 ms)"),
        ("0", true, "(looked once)"),
    ] {
        let (port, asked) = super::plain_runner::runner(&[("/tree", ios_screen())], absent());
        let port = port.to_string();
        let line = [
            "tap",
            "id:nothing",
            "--platform",
            "ios",
            "--timeout-ms",
            bound,
        ];
        let line = [&line[..], &["--runner-port", &port, "--json"]].concat();
        let out = smix(&m, &line)
            .env_remove("SMIX_RUNNER_PORT")
            .env_remove("SMIX_DEVICE")
            .output()
            .expect("smix runs");
        assert_ne!(out.status.code(), Some(0), "{}", text(&out));
        let said = object(&out, &line.join(" "));
        let message = said["message"].as_str().expect("a message");
        assert!(message.ends_with(suffix), "{said}");
        assert_eq!(said["lookedOnce"], once, "{said}");
        let spent = said["lookedMs"].as_u64().expect("lookedMs");
        assert!(spent < 3000, "looked for {spent} ms: {said}");
        let trees = count(&asked.methods(), TREE);
        if once {
            assert_eq!(trees, 1, "{said}");
        } else {
            assert!(
                trees > 1 && spent >= 400,
                "{trees} reads in {spent} ms: {said}"
            );
        }
        read += 1;
    }
    assert_eq!(read, 2);
    std::fs::remove_dir_all(&m).unwrap();
}
