//! `smix drag` looks for both of its ends in the same reads of the screen,
//! for as long as a tap on an element would, and sends no drag until both
//! are there.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::a_tap_looks_for_its_target_as_long_as_it_is_told::{TREE, count};
use super::an_act_is_read_back::{BUTTON, android_runner, android_screen, button, json};
use super::plain_runner::Asked;

const DRAG: &str = "POST /drag-at-norm-coord";
const OTHER: &str = "btn_other";

fn other() -> serde_json::Value {
    serde_json::json!({
        "rawType": "android.widget.Button", "identifier": OTHER,
        "bounds": { "x": 100, "y": 300, "w": 200, "h": 140 },
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
    })
}

/// `from` on the screen from the first read; `to` from the third on, or
/// never.
fn runner(to_arrives: bool) -> (u16, Asked) {
    let without = android_screen(serde_json::json!([button()]));
    let with = android_screen(serde_json::json!([button(), other()]));
    let last = if to_arrives { with } else { without.clone() };
    android_runner(&[
        ("/tree", without.clone()),
        ("/tree", without),
        ("/tree", last),
        (
            "/drag-at-norm-coord",
            json(serde_json::json!({ "ok": true })),
        ),
    ])
}

fn drag(tag: &str, port: u16) -> std::process::Output {
    let m = machine(tag);
    let port = port.to_string();
    let (from, to) = (format!("id:{BUTTON}"), format!("id:{OTHER}"));
    let out = smix(
        &m,
        &[
            "drag",
            &from,
            &to,
            "--platform",
            "android",
            "--runner-port",
            &port,
            "--json",
        ],
    )
    .env_remove("SMIX_RUNNER_PORT")
    .env_remove("SMIX_DEVICE")
    .output()
    .expect("smix runs");
    std::fs::remove_dir_all(&m).unwrap();
    out
}

#[test]
fn an_end_that_comes_at_the_third_read_is_waited_for() {
    let (port, asked) = runner(true);
    let out = drag("drag-waited", port);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let asked = asked.methods();
    let dragged = asked
        .iter()
        .position(|a| a == DRAG)
        .expect("the drag was sent");
    assert!(count(&asked[..dragged], TREE) >= 3, "{asked:?}");
    assert_eq!(count(&asked, DRAG), 1, "{asked:?}");
}

#[test]
fn an_end_that_never_comes_sends_no_drag_and_names_the_end() {
    let (port, asked) = runner(false);
    let out = drag("drag-never", port);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(count(&asked.methods(), DRAG), 0);
    let said = object(&out, "smix drag");
    let message = said["message"].as_str().expect("a message");
    assert!(message.starts_with("drag to "), "{said}");
}
