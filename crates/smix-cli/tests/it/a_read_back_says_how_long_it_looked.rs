//! A read back made again until it has an answer says how long it looked,
//! in `lookedMs`, whichever way the looking ended: what was asked was
//! read, the same other thing was read at two looks in a row, or the bound
//! passed. The sentence in `why` names the bound and not the time, so it
//! is the same however long the reads took. A read back made once has no
//! `lookedMs`.

use super::a_fill_answers_once_the_field_has_settled::tap_lands_on_email;
use super::a_read_back_looks_until_the_bound::{looked_ms, popups, took_the_bound};
use super::a_scope_is_taken_in_turn::machine;
use super::an_act_is_read_back::{ok, result_of, window};
use super::an_act_is_read_from_the_tree::field;
use super::plain_runner::runner;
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
fn the_same_other_text_at_two_looks_says_how_long_it_looked() {
    let m = machine("looked-settled");
    let upper = ("/tree", field(serde_json::json!({ "value": "ADA" })));
    let (port, _) = runner(&[upper, tap_lands_on_email()], ok());
    let fill = ["fill", "text:Email", "--text", "ada", "--platform", "ios"];
    let began = Instant::now();
    let said = result_of(&m, &fill, port);
    let took = began.elapsed();
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["why"],
        "the field reads back 3 characters that are not the 3 typed, and read the same at two \
         looks in a row",
    );
    let looked = looked_ms(&said);
    assert!(
        looked >= Duration::from_millis(100) && looked <= took,
        "it says it looked for {looked:?} and returned after {took:?}: {said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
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

/// `keys` of a result without `lookedMs`, which only a read back made
/// again carries, and then as whole milliseconds.
pub(super) fn looked_aside(said: &serde_json::Value, keys: &mut Vec<&str>) {
    if let Some(ms) = said.get("lookedMs") {
        assert!(ms.is_u64(), "lookedMs is not whole milliseconds: {said}");
    }
    keys.retain(|key| *key != "lookedMs");
}
