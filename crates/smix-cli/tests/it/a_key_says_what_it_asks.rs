//! `smix press-key` on an iPhone or iPad says what the key asks that can
//! be read back. tab and return ask that the focus moves: the focused
//! element is read until it is another one or the 3 s bound has passed,
//! and the result says how long that took in `lookedMs`. Every other key
//! has no read-back: it answers at once, unverified, with why for its kind
//! of key, and with no `lookedMs`.

use super::a_changed_state_is_read_back::reason_of;
use super::a_scope_is_taken_in_turn::machine;
use super::an_act_is_read_back::{ok, result_of};
use super::plain_runner::{Answer, runner};
use smix_driver::KeyAsks;
use smix_driver::key_route::KeyAsked;
use smix_input::KeyName;
use std::time::{Duration, Instant};

fn state(focused: Option<&str>) -> Answer {
    let focused =
        focused.map(|id| serde_json::json!({"identifier": id, "label": id, "role": "textField"}));
    Answer::new(
        "200 OK",
        serde_json::json!({
            "ok": true, "hardwareKeyboard": "not-connected", "device": "simulator",
            "udid": "0A000000-0000-4000-8000-0000000005C2", "focused": focused, "focusRead": true,
        })
        .to_string(),
    )
}

/// Every key, pressed through a runner that reports no keyboard state so
/// that each one reaches it: a key with no read-back says why for its kind
/// at once, and none says how long it looked.
#[test]
fn every_key_says_what_it_asks_and_only_tab_and_return_would_look() {
    let m = machine("key-asks");
    let (mut at_once, mut focus, mut back) = (0, 0, 0);
    for key in KeyName::ALL {
        if key == KeyName::Back {
            // `press-key back` is the back verb, read from what the runner saw
            back += 1;
            continue;
        }
        let (port, _) = runner(
            &[("/keyboard-state", Answer::new("404 Not Found", ""))],
            ok(),
        );
        let began = Instant::now();
        let said = result_of(&m, &["press-key", key.as_str(), "--platform", "ios"], port);
        let took = began.elapsed();
        assert_eq!(said["verified"], false, "{key}: {said}");
        assert!(said.get("lookedMs").is_none(), "{key}: {said}");
        match KeyAsks::of(&KeyAsked::Key(key)) {
            KeyAsks::Nothing(why) => {
                assert_eq!(said["why"], why, "{key}: {said}");
                assert!(took < Duration::from_secs(3), "{key} waited {took:?}");
                at_once += 1;
            }
            // no state was read, so nothing says whether the focus moved
            KeyAsks::FocusMoves => {
                assert_eq!(said["why"], reason_of("press-key"), "{key}: {said}");
                focus += 1;
            }
        }
    }
    assert_eq!((at_once, focus, back), (11, 2, 1));
    assert_eq!(at_once + focus + back, KeyName::ALL.len());
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn an_arrow_key_says_it_has_no_read_back() {
    let m = machine("key-arrow");
    let (port, asked) = runner(
        &[("/keyboard-state", Answer::new("404 Not Found", ""))],
        ok(),
    );
    let said = result_of(&m, &["press-key", "down", "--platform", "ios"], port);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["why"], "an arrow key has no read-back: it may move a caret, a selection or nothing",
        "{said}"
    );
    assert_eq!(asked.methods(), ["GET /keyboard-state", "POST /press-key"]);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn return_is_read_until_the_focus_moved_and_says_how_long_it_looked() {
    let m = machine("key-return-moved");
    let field = || ("/keyboard-state", state(Some("field")));
    let (port, asked) = runner(
        &[field(), field(), ("/keyboard-state", state(Some("next")))],
        ok(),
    );
    let said = result_of(&m, &["press-key", "return", "--platform", "ios"], port);
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(said["after"]["focused"]["identifier"], "next", "{said}");
    assert!(said["lookedMs"].is_u64(), "{said}");
    // one read before the key, then two after it until the focus moved
    assert_eq!(
        asked.methods(),
        [
            "GET /keyboard-state",
            "POST /press-key",
            "GET /keyboard-state",
            "GET /keyboard-state"
        ]
    );
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn return_whose_focus_stayed_names_the_bound_and_says_the_time_apart() {
    let m = machine("key-return-stayed");
    let (port, _) = runner(&[("/keyboard-state", state(Some("field")))], ok());
    let said = result_of(&m, &["press-key", "return", "--platform", "ios"], port);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["why"],
        "the focused element is the same before and after the key (the textField \"field\"), \
         after looking until the 3 s bound; what else the key did is the app's state",
        "{said}"
    );
    let looked = said["lookedMs"].as_u64().expect("lookedMs");
    assert!(looked >= 3000, "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}
