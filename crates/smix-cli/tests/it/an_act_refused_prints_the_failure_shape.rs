//! An act command that fails under `--json` prints the failure, not only
//! that it failed.
//!
//! Seen on a device: `smix hide-keyboard --json`, on a screen whose field
//! keeps focus, exited 1 for the runner's `keyboard_did_not_close` and
//! printed `{"ok": false, "verb": "hide-keyboard"}`. The code, the message
//! and whose failure it was were on stderr only, and the keyboard the
//! refusal was about was not in the object at all.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::plain_runner::{Answer, runner};
use super::side_by_side::side_by_side;
use std::path::Path;

/// The keys a failure has whatever failed.
pub(super) const FAILURE_KEYS: [&str; 11] = [
    "cause",
    "code",
    "device",
    "hint",
    "message",
    "ok",
    "stepIndex",
    "suggestions",
    "verb",
    "visibleElements",
    "visibleTotal",
];

const REFUSAL: &str = "refused_by_the_stand_in";

fn refusing() -> Answer {
    Answer::new(
        "200 OK",
        format!(r#"{{"ok":false,"error":"{REFUSAL}","saw":"a stand-in that refuses"}}"#),
    )
}

/// What `smix <args> --json` printed, having exited 1.
fn failure_of(m: &Path, args: &[&str], port: u16) -> serde_json::Value {
    let port = port.to_string();
    let mut line = args.to_vec();
    line.extend(["--runner-port", &port, "--json"]);
    let out = smix(m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(1),
        "`{what}` was refused by its runner and did not exit 1: {}",
        text(&out)
    );
    let said = object(&out, &what);
    assert_eq!(said["ok"], false, "`{what}`: {said}");
    assert_eq!(said["verb"], args[0], "`{what}`: {said}");
    for key in FAILURE_KEYS {
        assert!(
            said.get(key).is_some(),
            "`{what}` failed and its object has no `{key}`: {said}"
        );
    }
    for words in ["cause", "code", "message"] {
        assert!(
            said[words].as_str().is_some_and(|w| !w.is_empty()),
            "`{what}` failed and its `{words}` says nothing: {said}"
        );
    }
    assert!(
        smix_error::Cause::ALL
            .iter()
            .any(|c| said["cause"] == c.as_str()),
        "`{what}`: `cause` is not one of the seven: {said}"
    );
    assert!(said["suggestions"].is_array(), "`{what}`: {said}");
    said
}

/// The command line that makes the act command `dispatched` (a function of
/// the act family's dispatch file) reach its runner; `None` for the two
/// that read the screen and change nothing.
pub(super) fn line_for(dispatched: &str) -> Option<&'static [&'static str]> {
    Some(match dispatched {
        "find" | "wait_for" => return None,
        "tap" => &["tap", "point:50%,50%", "--platform", "ios"],
        "fill" => &[
            "fill",
            "id:name",
            "--text",
            "typed",
            "--platform",
            "android",
        ],
        "clear" => &["clear", "id:name", "--platform", "android"],
        "press_key" => &["press-key", "enter", "--platform", "android"],
        "scroll" => &[
            "scroll",
            "id:row",
            "--direction",
            "down",
            "--platform",
            "ios",
        ],
        "pinch" => &[
            "pinch",
            "point:50%,50%",
            "--from",
            "1",
            "--to",
            "2",
            "--platform",
            "ios",
        ],
        "rotate_crown" => &["rotate-crown", "1", "--platform", "ios"],
        "long_press" => &["long-press", "point:50%,50%", "--platform", "ios"],
        "drag" => &[
            "drag",
            "point:20%,50%",
            "point:80%,50%",
            "--platform",
            "android",
        ],
        "hover" => &["hover", "--away", "--platform", "android"],
        "window_size" => &["window-size", "800x600", "--platform", "android"],
        "swipe" => &["swipe", "--direction", "up", "--platform", "ios"],
        "hide_keyboard" => &["hide-keyboard", "--platform", "ios"],
        other => panic!(
            "the act family dispatches `{other}` and this test has no command line for it: \
             give it one, so its failure is held to the shape too"
        ),
    })
}

/// The functions the act family's dispatch file declares, one a command.
fn dispatched() -> Vec<String> {
    dispatched_by("act")
}

/// The functions `src/cmd/<family>.rs` declares, one a command.
pub(super) fn dispatched_by(family: &str) -> Vec<String> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("src/cmd/{family}.rs"));
    let text = std::fs::read_to_string(&source)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", source.display()));
    text.lines()
        .filter_map(|l| l.strip_prefix("pub(crate) async fn "))
        .map(|rest| rest.split('(').next().expect("a name").to_string())
        .collect()
}

#[test]
fn every_act_command_a_runner_refuses_says_code_message_and_cause() {
    let names = dispatched();
    assert_eq!(names.len(), 15, "{names:?}");
    let mut lines: Vec<&[&str]> = names.iter().filter_map(|n| line_for(n)).collect();
    // dispatched with the commands that read the screen, and it presses
    lines.push(&["system-popup-action", "popup-1", "button-1"]);
    let walked = side_by_side(&lines, |args| {
        let m = machine("act-refused");
        let (port, asked) = runner(&[], refusing());
        let said = failure_of(&m, args, port);
        assert!(
            !asked.methods().is_empty(),
            "{args:?} failed before it asked its runner anything: {said}"
        );
    });
    assert_eq!(walked.len(), 14);
}

fn tree_with_keyboard() -> Answer {
    Answer::new(
        "200 OK",
        serde_json::json!({
            "rawType": "application", "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0.0, "y": 0.0, "w": 402.0, "h": 874.0},
            "children": [{
                "rawType": "keyboard", "role": "keyboard", "enabled": true, "selected": false,
                "hasFocus": false, "visible": true,
                "bounds": {"x": 0.0, "y": 590.0, "w": 402.0, "h": 226.0}, "children": []
            }]
        })
        .to_string(),
    )
}

#[test]
fn a_keyboard_that_would_not_close_is_in_the_failure_as_it_was_read() {
    let mut platforms = 0;
    for platform in ["ios", "android"] {
        let m = machine("keyboard-refused");
        let refused = Answer::new(
            "200 OK",
            r#"{"ok":false,"error":"keyboard_did_not_close","saw":"tried key:Return; focus: input-password"}"#,
        );
        let (port, asked) = runner(
            &[("/hide-keyboard", refused), ("/tree", tree_with_keyboard())],
            Answer::new("200 OK", r#"{"ok":true}"#),
        );
        let said = failure_of(&m, &["hide-keyboard", "--platform", platform], port);
        assert!(
            said["message"].as_str().is_some_and(
                |m| m.contains("keyboard_did_not_close") && m.contains("input-password")
            ),
            "{platform}: the message does not carry the runner's refusal: {said}"
        );
        assert_eq!(said["code"], "DRIVER_ERROR", "{platform}: {said}");
        assert_eq!(
            said["after"],
            serde_json::json!({ "keyboard": true }),
            "{platform}: the keyboard was read after the refusal and is not in the \
             failure: {said}"
        );
        let asked = asked.methods();
        let told = asked.iter().position(|a| a == "POST /hide-keyboard");
        let read = asked.iter().rposition(|a| a == "GET /tree");
        assert!(
            told.is_some() && told < read,
            "{platform}: the tree was not read after the refusal: {asked:?}"
        );
        std::fs::remove_dir_all(&m).unwrap();
        platforms += 1;
    }
    assert_eq!(platforms, 2);
}
