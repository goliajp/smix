//! A field that reformats what is typed into it (a phone number, upper
//! case, a cut at a length) reads other text than was typed, and goes on
//! reading it: `fill` answers once two looks in a row read the same
//! thing, and looks for the whole bound only while the text is still on
//! its way or still changing.

use super::a_read_back_looks_until_the_bound::{looks_after, took_the_bound};
use super::a_scope_is_taken_in_turn::machine;
use super::an_act_is_read_back::{ok, result_of};
use super::an_act_is_read_from_the_tree::field;
use super::plain_runner::{Answer, runner};
use std::time::{Duration, Instant};

const FILL: [&str; 6] = ["fill", "text:Email", "--text", "ada", "--platform", "ios"];

/// The tap a named field is given before the typing, landed on `Email`.
pub(super) fn tap_lands_on_email() -> (&'static str, Answer) {
    let chain = serde_json::json!({ "ok": true, "chain": [{ "identifier": "", "label": "Email",
        "frame": { "x": 20.0, "y": 100.0, "w": 360.0, "h": 40.0 } }] });
    (
        "/tap-at-norm-coord",
        Answer::new("200 OK", chain.to_string()),
    )
}

/// `count` reads of the field, each holding other text than the one
/// before it and none of them the start of what is typed.
fn changing(count: usize) -> Vec<(&'static str, Answer)> {
    (0..count)
        .map(|n| {
            let value = format!("x{n}");
            ("/tree", field(serde_json::json!({ "value": value })))
        })
        .collect()
}

#[test]
fn text_that_changes_and_then_is_the_text_typed_is_verified() {
    let m = machine("fill-changing-then-whole");
    // more changing reads than the fill makes before it types
    let mut reads = changing(5);
    reads.push(("/tree", field(serde_json::json!({ "value": "ada" }))));
    reads.push(tap_lands_on_email());
    let (port, asked) = runner(&reads, ok());
    let said = result_of(&m, &FILL, port);
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    let asked = asked.methods();
    assert!(
        looks_after(&asked, "POST /fill", "GET /tree") > 1,
        "the field was read once after the typing: {asked:?}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn other_text_read_the_same_at_two_looks_is_the_answer_at_once() {
    let m = machine("fill-settled");
    let upper = ("/tree", field(serde_json::json!({ "value": "ADA" })));
    let (port, asked) = runner(&[upper, tap_lands_on_email()], ok());
    let began = Instant::now();
    let said = result_of(&m, &FILL, port);
    let took = began.elapsed();
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["after"], serde_json::json!({ "chars": 3 }), "{said}");
    let asked = asked.methods();
    assert_eq!(
        looks_after(&asked, "POST /fill", "GET /tree"),
        2,
        "looks after the typing: {asked:?}"
    );
    assert!(
        took < Duration::from_millis(2000),
        "a field that had settled was looked at for {took:?}: {said}"
    );
    assert_eq!(
        said["why"],
        "the field reads back 3 characters that are not the 3 typed, and read the same at two \
         looks in a row",
        "{said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn text_that_changes_at_every_look_is_looked_at_for_the_bound() {
    let m = machine("fill-never-settling");
    // more reads than the bound has room for, so no two looks read the same
    let mut reads = changing(400);
    reads.push(tap_lands_on_email());
    let (port, asked) = runner(&reads, ok());
    let began = Instant::now();
    let said = result_of(&m, &FILL, port);
    let took = began.elapsed();
    assert_eq!(said["verified"], false, "{said}");
    took_the_bound(&said, took);
    let asked = asked.methods();
    let looks = looks_after(&asked, "POST /fill", "GET /tree");
    assert!(
        looks > 2 && looks < reads.len(),
        "{looks} looks of {} changing reads",
        reads.len()
    );
    std::fs::remove_dir_all(&m).unwrap();
}
