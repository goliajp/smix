//! `smix pinch` looks for the element it is about for as long as a tap on
//! it would, and sends no pinch until it is there.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::a_tap_looks_for_its_target_as_long_as_it_is_told::{TREE, count};
use super::an_act_is_read_back::{BUTTON, android_runner, android_screen, button, json};
use super::plain_runner::Answer;
use serde_json::{Value, json as value};

const PINCH: &str = "POST /pinch-at-norm-coord";

/// `smix pinch id:<BUTTON>` on a runner that answers `/tree` with each of
/// `trees` in turn, the last from then on: its exit code, its object, and
/// the requests it sent.
fn pinch(tag: &str, trees: &[Answer]) -> (Option<i32>, Value, Vec<String>) {
    let mut paths: Vec<(&str, Answer)> = trees.iter().map(|t| ("/tree", t.clone())).collect();
    paths.push(("/pinch-at-norm-coord", json(value!({ "ok": true }))));
    let (port, asked) = android_runner(&paths);
    let m = machine(tag);
    let (port, target) = (port.to_string(), format!("id:{BUTTON}"));
    let line = [
        "pinch",
        &target,
        "--from",
        "1",
        "--to",
        "2",
        "--platform",
        "android",
        "--runner-port",
        &port,
        "--json",
    ];
    let out = smix(&m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    std::fs::remove_dir_all(&m).unwrap();
    let said = object(&out, "smix pinch");
    assert!(said.is_object(), "{}", text(&out));
    (out.status.code(), said, asked.methods())
}

#[test]
fn an_element_that_comes_at_the_third_read_is_waited_for() {
    let empty = android_screen(value!([]));
    let with = android_screen(value!([button()]));
    let (code, said, asked) = pinch("pinch-waited", &[empty.clone(), empty, with]);
    assert_eq!(count(&asked, PINCH), 1, "{said} {asked:?}");
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(count(&asked, TREE), 3, "{asked:?}");
}

#[test]
fn an_element_that_never_comes_sends_no_pinch() {
    let (code, said, asked) = pinch("pinch-never", &[android_screen(value!([]))]);
    assert_eq!(count(&asked, PINCH), 0, "{said}");
    assert!(count(&asked, TREE) > 1, "{asked:?}");
    assert_ne!(code, Some(0), "{said}");
    assert_eq!(said["code"], "ELEMENT_NOT_FOUND", "{said}");
    assert_eq!(said["cause"], "flow", "{said}");
}

fn frameless() -> Answer {
    json(value!({
        "rawType": "hierarchy", "enabled": true, "selected": false, "hasFocus": false,
        "visible": true, "bounds": { "x": 0, "y": 0, "w": 0, "h": 0 },
        "children": [button()],
    }))
}

#[test]
fn an_app_frame_that_comes_at_the_second_read_is_waited_for() {
    let framed = android_screen(value!([button()]));
    let (code, said, asked) = pinch("pinch-frame-recovered", &[frameless(), framed]);
    assert_eq!(count(&asked, PINCH), 1, "{said} {asked:?}");
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(count(&asked, TREE), 2, "{asked:?}");
}

#[test]
fn an_app_frame_that_never_comes_sends_no_pinch() {
    let (code, said, asked) = pinch("pinch-frameless", &[frameless()]);
    assert_eq!(count(&asked, PINCH), 0, "{said}");
    assert!(count(&asked, TREE) > 1, "{asked:?}");
    assert_ne!(code, Some(0), "{said}");
    assert_eq!(said["cause"], "flow", "{said}");
    let message = said["message"].as_str().expect("a message");
    assert!(
        message.ends_with("no centre to pinch about: UnknownAppFrame"),
        "{said}"
    );
}
