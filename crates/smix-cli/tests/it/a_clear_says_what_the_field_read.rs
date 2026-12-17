//! `smix clear` beside `smix fill`: what each answers for a field that was
//! read, one that could not be, and one that did not take the focus, plain
//! and with `--force-key-events`, on both platforms.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{android_runner, android_screen, delivered_to, json, ok};
use super::an_act_is_read_from_the_tree::{field, tap_lands_on_email};
use super::an_act_refused_prints_the_failure_shape::FAILURE_KEYS;
use super::plain_runner::{Answer, Asked, runner};
use serde_json::{Value, json as value};
use std::process::Output;

const FLAG: &str = "--force-key-events";
const VERBS: [&str; 2] = ["fill", "clear"];
const PLATFORMS: [&str; 2] = ["ios", "android"];

/// Each verb on each platform, plain and with the flag.
fn lines() -> Vec<(&'static str, &'static str, bool)> {
    let mut lines = Vec::new();
    for verb in VERBS {
        for platform in PLATFORMS {
            lines.extend([(verb, platform, false), (verb, platform, true)]);
        }
    }
    assert_eq!(lines.len(), 8);
    lines
}

/// The route whose answer a verb is judged by.
fn route(verb: &str, platform: &str) -> &'static str {
    match (verb, platform) {
        ("fill", "ios") => "/fill",
        ("clear", "ios") => "/clear",
        ("fill", _) => "/input-text",
        (_, _) => "/clear-text",
    }
}

/// `smix <verb> text:Email`, whose runner answers `body` on the judged route.
fn ran(verb: &str, platform: &str, forced: bool, json_flag: bool, body: &Value) -> (Output, Asked) {
    ran_answered(verb, platform, forced, json_flag, json(body.clone()))
}

/// [`ran`], with the judged route answering `answer` as it is.
fn ran_answered(
    verb: &str,
    platform: &str,
    forced: bool,
    json_flag: bool,
    answer: Answer,
) -> (Output, Asked) {
    let judged = route(verb, platform);
    let (port, asked) = if platform == "android" {
        let screen = android_screen(value!([{
            "rawType": "android.widget.EditText", "role": "textField", "identifier": "email",
            "label": "Email", "enabled": true, "selected": false, "hasFocus": true,
            "visible": true, "bounds": { "x": 30, "y": 200, "w": 500, "h": 80 },
        }]));
        let emptied = value!({"ok": true, "beforeLength": 0, "heldLength": 0,
            "readOutcome": "matched", "focusJudged": "in"});
        let mut paths = vec![
            ("/tree", screen),
            ("/tap-at-norm-coord", delivered_to("email", None)),
            (judged, answer.clone()),
        ];
        if verb == "fill" {
            paths.push(("/clear-text", json(emptied)));
        }
        android_runner(&paths)
    } else {
        let paths = [
            ("/tree", field(value!({}))),
            tap_lands_on_email(),
            (judged, answer.clone()),
        ];
        runner(&paths, ok())
    };
    let port = port.to_string();
    let mut line = vec![
        verb,
        "text:Email",
        "--platform",
        platform,
        "--runner-port",
        &port,
    ];
    if verb == "fill" {
        line.extend(["--text", "hello"]);
    }
    if forced {
        line.push(FLAG);
    }
    if json_flag {
        line.push("--json");
    }
    let m = machine("clear-reading");
    let out = smix(&m, &line)
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    std::fs::remove_dir_all(&m).expect("the test's own machine directory");
    (out, asked)
}

fn said(out: &Output, verb: &str, status: i32) -> Value {
    assert_eq!(out.status.code(), Some(status), "{}", text(out));
    let said = object(out, verb);
    assert_eq!(said["verb"], verb, "{said}");
    said
}

/// A field that held `before` characters and was read as asked.
fn as_asked(verb: &str, before: usize) -> Value {
    let held = if verb == "fill" { 5 } else { 0 };
    value!({
        "ok": true, "readOutcome": "matched", "masked": false, "identifiedBy": "node",
        "beforeLength": before, "heldLength": held, "focusJudged": "in",
    })
}

/// The last request on the judged route: its body and its dispatch mode.
fn judged_request(asked: &Asked, verb: &str, platform: &str) -> (Value, Option<String>) {
    let log = asked.lock().expect("the runner's log");
    let at = log
        .iter()
        .rposition(|(path, _)| path == route(verb, platform))
        .expect("the judged route was asked");
    (log[at].1.clone(), asked.modes()[at].clone())
}

#[test]
fn a_field_read_as_asked_is_verified_and_says_what_it_held_before() {
    for (verb, platform, forced) in lines() {
        for before in [0, 7] {
            let body = as_asked(verb, before);
            let (out, _) = ran(verb, platform, forced, true, &body);
            let result = said(&out, verb, 0);
            let at = format!("{verb} {platform} forced={forced} before={before}: {result}");
            assert_eq!(result["ok"], true, "{at}");
            // an Android fill says what its clear read, which held nothing
            if !(verb == "fill" && platform == "android") {
                let held = value!({"chars": before, "masked": false});
                assert_eq!(result["before"], held, "{at}");
            }
            assert!(result.get("warning").is_none(), "{at}");
            assert_eq!(result["verified"], true, "{at}");
            assert_eq!(result["focusJudged"], "in", "{at}");
            assert!(result["why"].is_null(), "{at}");
        }
    }
}

#[test]
fn a_clear_says_so_in_one_line() {
    let mut walked = 0;
    for platform in PLATFORMS {
        let (out, _) = ran("clear", platform, false, false, &as_asked("clear", 7));
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(said.trim_end(), "cleared text:Email", "{said}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[test]
fn a_field_that_could_not_be_read_is_not_verified_and_exits_0() {
    let no_value = value!({
        "ok": true, "readOutcome": "unread", "unreadBecause": "no_value", "focusJudged": "in",
    });
    for (verb, platform, forced) in lines() {
        let (out, _) = ran(verb, platform, forced, true, &no_value);
        let result = said(&out, verb, 0);
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["verified"], false, "{result}");
        assert_eq!(result["readOutcome"], "unread", "{result}");
        assert_eq!(
            result["why"], "the field has no value the runner can read",
            "{result}"
        );
        let (out, _) = ran(verb, platform, forced, false, &no_value);
        let told = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(told.matches("not verified: ").count(), 1, "{told}");
    }
}

#[test]
fn a_reading_with_no_judged_focus_is_unread_with_its_word_and_one_warning() {
    let mut walked = 0;
    for (verb, platform, forced) in lines() {
        // the iOS runner with the flag goes on after any look, and says which
        let words: &[&str] = if forced && platform == "ios" {
            &["tappedNotSeen", "noFocusSeen", "elsewhere"]
        } else {
            &["tappedNotSeen"]
        };
        for word in words {
            // a read the field matched, or a clear that read it empty
            let mut body = as_asked(verb, 7);
            body["focusJudged"] = (*word).into();
            let (out, _) = ran(verb, platform, forced, true, &body);
            let result = said(&out, verb, 0);
            let at = format!("{verb} {platform} forced={forced}: {result}");
            assert_eq!(result["verified"], false, "{at}");
            assert_eq!(result["readOutcome"], "unread", "{at}");
            assert_eq!(result["focusJudged"], *word, "{at}");
            assert_eq!(result["warning"], result["why"], "{at}");
            let warning = result["warning"].as_str().expect("a warning");
            let forced_ios = forced && platform == "ios";
            let old_text = warning.ends_with("old text may remain in the field");
            assert_eq!(old_text, forced_ios, "{at}");
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            let told = stderr.lines().filter(|l| l.starts_with("warning: "));
            assert_eq!(told.collect::<Vec<_>>(), [format!("warning: {warning}")]);
            walked += 1;
        }
    }
    assert_eq!(walked, 12);
}

#[test]
fn a_field_that_did_not_take_the_focus_fails_and_names_the_flag_on_ios_only() {
    let elsewhere = value!({
        "ok": false, "error": "focus_not_in_target", "tappedTakesText": true, "waitedMs": 6000,
        "focused": { "identifier": "other", "type": "textField", "frame": [0.0, 0.0, 1.0, 1.0] },
    });
    let not_seen = value!({
        "ok": false, "error": "focus_not_seen", "waitedMs": 6000,
        "saw": "no element held the keyboard focus for 6.0 s",
    });
    let no_field = value!({
        "ok": false, "status": "no_focused_field", "deletes": 0, "clears": 0, "held": -1,
        "saw": "no field that takes text held the focus",
    });
    let mut rows = Vec::new();
    for (verb, platform, forced) in lines() {
        match (verb, platform) {
            ("clear", "android") => rows.push((verb, platform, forced, &no_field)),
            (_, "ios") if !forced => rows.push((verb, platform, forced, &not_seen)),
            // the iOS runner with the flag goes on and never refuses
            (_, "ios") => continue,
            (_, _) => {}
        }
        rows.push((verb, platform, forced, &elsewhere));
    }
    assert_eq!(rows.len(), 10);
    for (verb, platform, forced, refusal) in rows {
        let (out, _) = ran(verb, platform, forced, true, refusal);
        let failure = said(&out, verb, 1);
        for key in FAILURE_KEYS {
            assert!(failure.get(key).is_some(), "no `{key}`: {failure}");
        }
        assert_eq!(failure["ok"], false, "{failure}");
        assert_eq!(failure["code"], "ELEMENT_NOT_FOUND", "{failure}");
        assert!(failure.get("focusJudged").is_none(), "{failure}");
        let hint = failure["hint"].as_str().expect("a hint");
        assert!(hint.contains("covers the field"), "{hint}");
        if platform == "ios" {
            assert!(hint.contains(&format!("pass {FLAG}: ")), "{hint}");
            assert!(hint.contains("old text may remain"), "{hint}");
        } else {
            assert_eq!(hint.matches(FLAG).count(), 0, "{hint}");
            assert!(hint.ends_with("still loading."), "{hint}");
        }
    }
}

#[test]
fn an_android_fill_the_runner_found_no_focused_field_for_says_the_field_took_no_focus() {
    let saw = "no editable field had focus after 6000ms.";
    let no_field = value!({"error": "no_focused_field", "message": saw, "windows": []});
    for forced in [false, true] {
        let refused = Answer::new("500 Internal Server Error", no_field.to_string());
        let (out, _) = ran_answered("fill", "android", forced, true, refused);
        let failure = said(&out, "fill", 1);
        assert_eq!(failure["code"], "ELEMENT_NOT_FOUND", "{failure}");
        let message = failure["message"].as_str().expect("a message");
        assert!(
            message.contains(&format!(
                "was tapped and did not take keyboard focus, so nothing was typed: {saw}"
            )),
            "{message}"
        );
        let hint = failure["hint"].as_str().expect("a hint");
        assert_eq!(hint.matches(FLAG).count(), 0, "{hint}");
    }
}

#[test]
fn the_flag_is_the_request_s_mode_and_the_request_still_names_its_target() {
    let mut walked = 0;
    for (verb, platform, forced) in lines() {
        let (out, asked) = ran(verb, platform, forced, true, &as_asked(verb, 7));
        said(&out, verb, 0);
        let (body, mode) = judged_request(&asked, verb, platform);
        let at = format!("{verb} {platform} forced={forced}: {body}");
        assert_eq!(mode.as_deref(), forced.then_some("key-events"), "{at}");
        assert!(body.get("tapped").is_some(), "{at}");
        assert!(body.get("key_events").is_none(), "{at}");
        assert!(body.get("keyEvents").is_none(), "{at}");
        walked += 1;
    }
    assert_eq!(walked, 8);
}

#[test]
fn a_clear_that_names_no_field_is_refused_before_anything_is_asked() {
    let mut walked = 0;
    for (selector, words) in [
        ("ocrText:Email", "an OCR hit is a text frame"),
        ("point:50%,50%", "there is nothing here to clear"),
    ] {
        let m = machine("clear-no-field");
        let (port, asked) = runner(&[], ok());
        let port = port.to_string();
        let line = [
            "clear",
            selector,
            "--platform",
            "ios",
            "--runner-port",
            &port,
            "--json",
        ];
        let out = smix(&m, &line)
            .env_remove("SMIX_DEVICE")
            .output()
            .expect("smix runs");
        let failure = said(&out, "clear", 1);
        assert_eq!(failure["cause"], "flow", "{failure}");
        let message = failure["message"].as_str().expect("a message");
        assert!(message.contains(words), "{message}");
        assert_eq!(asked.methods(), Vec::<String>::new());
        std::fs::remove_dir_all(&m).expect("the test's own machine directory");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[test]
fn a_clear_of_the_focused_field_taps_nothing() {
    let m = machine("clear-focused");
    let (port, asked) = runner(&[("/clear", json(as_asked("clear", 7)))], ok());
    let port = port.to_string();
    let line = [
        "clear",
        "focused",
        "--platform",
        "ios",
        "--runner-port",
        &port,
        "--json",
    ];
    let out = smix(&m, &line)
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    let result = said(&out, "clear", 0);
    assert_eq!(result["verified"], true, "{result}");
    assert!(result.get("focusJudged").is_none(), "{result}");
    assert_eq!(asked.methods(), ["POST /clear"]);
    std::fs::remove_dir_all(&m).expect("the test's own machine directory");
}
