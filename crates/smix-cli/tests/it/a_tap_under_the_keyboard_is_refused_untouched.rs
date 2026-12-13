//! A tap whose target shows only where the keyboard is, the row of
//! suggestions above the keys included, is refused with `NOT_VISIBLE` and
//! nothing is touched: a touch there goes to the keyboard. The tree is one
//! an iPhone's runner read with the fixture app's ask button between the
//! keys and the row above them. A tap at a point is sent where it is told.

use super::a_chain_hit_is_said_the_same_everywhere::{ios_runner, landed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::result_of;
use super::plain_runner::{Answer, Asked};
use serde_json::Value;

const ASK: &str = "fixture-ask-notifications";
const TOUCH: &str = "POST /tap-at-norm-coord";

fn keys_with_the_bar_above() -> Value {
    serde_json::from_str(include_str!(
        "../../../smix-host-coord-resolver/tests/it/fixtures/keys-with-the-bar-above.json"
    ))
    .expect("the fixture is a tree")
}

fn keyboards(n: &Value) -> usize {
    usize::from(n["rawType"] == "keyboard")
        + n["children"]
            .as_array()
            .map_or(0, |c| c.iter().map(keyboards).sum())
}

/// The same tree without the window that holds the keyboard.
fn without_the_keyboard() -> Value {
    let mut tree = keys_with_the_bar_above();
    let windows = tree["children"].as_array_mut().expect("windows");
    assert_eq!(
        keyboards(&windows[2]),
        1,
        "the third window holds the keyboard"
    );
    windows.remove(2);
    assert_eq!(keyboards(&tree), 0);
    tree
}

fn runner_with(tree: &Value) -> (u16, Asked) {
    let tree = Answer::new("200 OK", tree.to_string());
    ios_runner(vec![tree], vec![landed(ASK)])
}

fn touches(asked: &Asked) -> usize {
    asked.methods().iter().filter(|m| *m == TOUCH).count()
}

#[test]
fn a_tap_on_a_button_the_keyboard_covers_is_refused_and_touches_nothing() {
    let tree = keys_with_the_bar_above();
    assert_eq!(keyboards(&tree), 1);
    let (port, asked) = runner_with(&tree);
    let m = machine("under-keys");
    let port = port.to_string();
    let target = format!("id:{ASK}");
    let line = [
        "tap",
        &target,
        "--platform",
        "ios",
        "--timeout-ms",
        "0",
        "--runner-port",
        &port,
        "--json",
    ];
    let out = smix(&m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, &format!("smix {}", line.join(" ")));
    assert_eq!(said["code"], "NOT_VISIBLE", "{said}");
    // the part of the button that shows, wholly inside the keyboard's extent
    // (the keys from y 590 and the row above them from y 546)
    let expected = format!(
        "{} is under the keyboard (171,559 93.33333333333331×42.33333333333326) wherever it \
         shows, so a touch on it would go there instead; nothing was touched (looked once)",
        smix_selector::describe_selector(&smix_sdk::id(ASK))
    );
    assert_eq!(said["message"], expected.as_str(), "{said}");
    let hint = said["hint"].as_str().expect("a hint");
    assert!(hint.contains("hideKeyboard"), "{said}");
    assert_eq!(touches(&asked), 0, "{:?}", asked.methods());
}

#[test]
fn the_same_tap_without_the_keyboard_is_sent_and_verified() {
    let (port, asked) = runner_with(&without_the_keyboard());
    let m = machine("no-keys");
    let target = format!("id:{ASK}");
    let said = result_of(&m, &["tap", &target, "--platform", "ios"], port);
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(touches(&asked), 1, "{:?}", asked.methods());
}

/// A point is touched where it is told: one in the row above the keys is
/// sent, and answered as the same point on the screen without a keyboard.
#[test]
fn a_tap_at_a_point_on_the_keyboard_is_sent_as_it_always_was() {
    let line = ["tap", "point:50%,66%", "--platform", "ios"];
    let mut said = Vec::new();
    for tree in [keys_with_the_bar_above(), without_the_keyboard()] {
        let (port, asked) = runner_with(&tree);
        let m = machine("point-keys");
        said.push(result_of(&m, &line, port));
        assert_eq!(touches(&asked), 1, "{:?}", asked.methods());
    }
    assert_eq!(said.len(), 2);
    assert_eq!(said[0], said[1]);
}
