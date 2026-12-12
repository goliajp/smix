//! `smix tap --timeout-ms <n>` is the most the tap looks in all: a target
//! found and then covered at every touch is aimed at again only inside the
//! same bound, so 0 is one aim and one touch, and a bound longer than the
//! driver's usual wait is kept to.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::a_tap_looks_for_its_target_as_long_as_it_is_told::{TOUCH, TREE, count, failed_tap};
use super::an_act_is_read_back::{BUTTON, android_runner, android_screen, button, json as answer};
use super::plain_runner::{Answer, Asked};
use serde_json::json;

/// An Android runner whose screen always holds the button, and which
/// answers every touch that something is drawn over it.
fn covered() -> (u16, Asked) {
    let refused = json!({ "error": "target_covered_before_touch", "saw": "id=toast" });
    android_runner(&[
        ("/tree", android_screen(json!([button()]))),
        (
            "/tap-at-norm-coord",
            Answer::new("409 Conflict", refused.to_string()),
        ),
    ])
}

#[test]
fn a_covered_target_with_a_timeout_of_0_is_touched_once_and_the_tap_says_it_looked_once() {
    let (port, asked) = covered();
    let target = format!("id:{BUTTON}");
    let (said, _) = failed_tap("covered-once", &target, &["--timeout-ms", "0"], port);
    assert_eq!(count(&asked.methods(), TOUCH), 1, "{said}");
    assert_eq!(said["code"], "NOT_VISIBLE", "{said}");
    assert_eq!(said["lookedOnce"], true, "{said}");
    let message = said["message"].as_str().expect("a message");
    assert!(message.ends_with("(looked once)"), "{said}");
    let spent = said["lookedMs"].as_u64().expect("lookedMs");
    assert!(spent < 2000, "one look took {spent} ms: {said}");
}

/// The driver's usual wait is 5 s; a bound of 6 s is kept to, not cut at
/// the usual wait.
#[test]
fn a_covered_target_is_aimed_at_again_for_the_whole_bound_given() {
    let (port, asked) = covered();
    let target = format!("id:{BUTTON}");
    let (said, _) = failed_tap("covered-long", &target, &["--timeout-ms", "6000"], port);
    assert!(count(&asked.methods(), TOUCH) > 1, "{said}");
    assert_eq!(said["code"], "NOT_VISIBLE", "{said}");
    let message = said["message"].as_str().expect("a message");
    assert!(message.ends_with("(looked for up to 6000 ms)"), "{said}");
    let spent = said["lookedMs"].as_u64().expect("lookedMs");
    assert!(
        (6000..9000).contains(&spent),
        "looked for {spent} ms: {said}"
    );
}

/// `smix tap` with `line` against `port`, expected to fail: its output.
fn failing(m: &std::path::Path, line: &[&str], port: u16) -> std::process::Output {
    let port = port.to_string();
    let line = [line, &["--platform", "android", "--runner-port", &port]].concat();
    let out = smix(m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    out
}

/// `--then-screenshot` passes the bound down: 0 reads the screen once, and
/// the sentence a person reads ends with it on its own line, above the
/// screen printed under it.
#[test]
fn a_tap_then_screenshot_with_a_timeout_of_0_reads_the_screen_once() {
    let m = machine("shot-once");
    let shot = m.join("after.png");
    let shot = shot.to_str().expect("a utf-8 path");
    let mut rows = 0;
    for json in [true, false] {
        let (port, asked) = android_runner(&[("/tree", android_screen(json!([])))]);
        let mut line = vec!["tap", "id:nothing", "--then-screenshot", shot];
        line.extend(["--timeout-ms", "0"]);
        if json {
            line.push("--json");
        }
        let out = failing(&m, &line, port);
        assert_eq!(count(&asked.methods(), TREE), 1, "{}", text(&out));
        if json {
            let said = object(&out, &line.join(" "));
            assert_eq!(said["code"], "ELEMENT_NOT_FOUND", "{said}");
            assert_eq!(said["lookedOnce"], true, "{said}");
            let message = said["message"].as_str().expect("a message");
            assert!(message.ends_with("(looked once)"), "{said}");
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            let sentence = err
                .lines()
                .find(|l| l.contains("FAIL [ELEMENT_NOT_FOUND]"))
                .unwrap_or_else(|| panic!("no sentence: {err}"));
            assert!(sentence.ends_with("(looked once)"), "{err}");
            assert_eq!(err.matches("(looked once)").count(), 1, "{err}");
        }
        assert!(!std::path::Path::new(shot).exists(), "a frame was written");
        rows += 1;
    }
    assert_eq!(rows, 2);
    std::fs::remove_dir_all(&m).unwrap();
}

/// A point takes no bound, and is refused before the runner is asked.
#[test]
fn a_point_with_a_timeout_is_refused_without_asking_the_runner() {
    let (port, asked) = android_runner(&[("/tree", android_screen(json!([button()])))]);
    let (said, code) = failed_tap("point", "point:0.5,0.5", &["--timeout-ms", "100"], port);
    assert_eq!(code, Some(1), "{said}");
    let message = said["message"].as_str().expect("a message");
    assert!(message.contains("--timeout-ms takes a selector"), "{said}");
    assert_eq!(asked.methods(), Vec::<String>::new(), "{said}");
}

/// A touch that went in and landed on something else did not end a look,
/// so it says nothing about looking.
#[test]
fn a_missed_touch_says_nothing_about_how_long_it_looked() {
    let elsewhere = json!({
        "ok": true,
        "chain": [{
            "identifier": "toast", "label": "",
            "frame": { "x": 0, "y": 0, "w": 1080, "h": 300 },
        }],
        "complete": true, "reader": "accessibility", "x": 540, "y": 1170,
    });
    let (port, asked) = android_runner(&[
        ("/tree", android_screen(json!([button()]))),
        ("/tap-at-norm-coord", answer(elsewhere)),
    ]);
    let target = format!("id:{BUTTON}");
    let (said, _) = failed_tap("missed", &target, &["--timeout-ms", "0"], port);
    assert_eq!(count(&asked.methods(), TOUCH), 1, "{said}");
    assert_eq!(said["code"], "TAP_MISSED", "{said}");
    let message = said["message"].as_str().expect("a message");
    assert!(!message.contains("(looked"), "{said}");
    assert!(said.get("lookedMs").is_none(), "{said}");
    assert!(said.get("lookedOnce").is_none(), "{said}");
}
