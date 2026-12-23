//! `smix press-key` on an iPhone or iPad says what the key asks that can
//! be read back. tab, return and shift+tab ask that the focus moves: the
//! focused element is read until it is another one or the 3 s bound has
//! passed, and the result says how long that took in `lookedMs`. Every
//! other key has no read-back: it answers at once, unverified, with why
//! for its kind of key, and with no `lookedMs`. Where the runner reports no
//! keyboard state, a device button keeps its sentence and every other key
//! has the general reason.

use super::a_changed_state_is_read_back::reason_of;
use super::a_scope_is_taken_in_turn::machine;
use super::an_act_is_read_back::{ok, result_of};
use super::plain_runner::{Answer, runner};
use smix_input::KeyName;
use std::time::{Duration, Instant};

const DEVICE_BUTTON: &str =
    "a device button has no read-back: it acts on the device and not on the focused element";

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
/// that each one reaches it: a device button says why for its kind, every
/// other key the general reason, at once, and none says how long it looked.
#[test]
fn every_key_where_no_keyboard_state_is_read_says_only_a_device_button_s_kind() {
    let m = machine("key-asks");
    let (mut button, mut general, mut back) = (0, 0, 0);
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
        assert!(took < Duration::from_secs(3), "{key} waited {took:?}");
        if said["why"] == DEVICE_BUTTON {
            button += 1;
        } else {
            assert_eq!(said["why"], reason_of("press-key"), "{key}: {said}");
            general += 1;
        }
    }
    // home, lock, volume up, volume down
    assert_eq!((button, general, back), (4, 9, 1));
    assert_eq!(button + general + back, KeyName::ALL.len());
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn an_arrow_where_no_keyboard_state_is_read_has_the_general_reason() {
    let m = machine("key-arrow");
    let (port, asked) = runner(
        &[("/keyboard-state", Answer::new("404 Not Found", ""))],
        ok(),
    );
    let said = result_of(&m, &["press-key", "down", "--platform", "ios"], port);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], reason_of("press-key"), "{said}");
    assert_eq!(asked.methods(), ["GET /keyboard-state", "POST /press-key"]);
    std::fs::remove_dir_all(&m).unwrap();
}

/// space and delete without a hardware keyboard are the software
/// keyboard's: the state is read before the key and nothing after it.
#[test]
fn space_and_delete_on_the_software_keyboard_say_their_kind_at_once() {
    let m = machine("key-software");
    let cases = [
        (
            "space",
            "a space key has no read-back: it may type a space, press the focused control or \
             nothing",
        ),
        (
            "delete",
            "a delete key has no read-back: it may remove a character, a selection or nothing",
        ),
    ];
    for (key, why) in cases {
        let (port, asked) = runner(&[("/keyboard-state", state(Some("field")))], ok());
        let said = result_of(&m, &["press-key", key, "--platform", "ios"], port);
        assert_eq!(said["verified"], false, "{key}: {said}");
        assert_eq!(said["why"], why, "{key}: {said}");
        assert!(said.get("lookedMs").is_none(), "{key}: {said}");
        assert_eq!(
            said["after"]["sentAs"], "software keyboard",
            "{key}: {said}"
        );
        assert_eq!(
            asked.methods(),
            ["GET /keyboard-state", "POST /press-key"],
            "{key}"
        );
    }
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
