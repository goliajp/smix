//! `smix press-key` on an iPhone or iPad: the key goes where the keyboard
//! state the runner reports says, the result says how it was sent and what
//! had focus before and after, and a key the software keyboard does not
//! have is refused with the setting that connects a hardware keyboard.

use super::a_changed_state_is_read_back::reason_of;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{ok, result_of};
use super::plain_runner::{Answer, Asked, runner};
use std::path::Path;

const UDID: &str = "0A000000-0000-4000-8000-0000000005C1";

fn state(keyboard: &str, focused: Option<&str>) -> Answer {
    let focused =
        focused.map(|id| serde_json::json!({"identifier": id, "label": id, "role": "textField"}));
    Answer::new(
        "200 OK",
        serde_json::json!({
            "ok": true, "hardwareKeyboard": keyboard, "device": "simulator", "udid": UDID,
            "focused": focused, "focusRead": true,
        })
        .to_string(),
    )
}

/// `smix press-key <key> --platform ios` on `port`, expected to fail: what it said.
fn refused(m: &Path, key: &str, port: u16) -> String {
    let port = port.to_string();
    let out = smix(
        m,
        &[
            "press-key",
            key,
            "--platform",
            "ios",
            "--runner-port",
            &port,
        ],
    )
    .env_remove("SMIX_RUNNER_PORT")
    .env_remove("SMIX_DEVICE")
    .output()
    .expect("smix runs");
    assert_ne!(
        out.status.code(),
        Some(0),
        "`press-key {key}` was not pressed and exited 0: {}",
        text(&out)
    );
    text(&out)
}

fn pressed(asked: &Asked) -> usize {
    asked
        .methods()
        .iter()
        .filter(|m| m.as_str() == "POST /press-key")
        .count()
}

#[test]
fn a_device_with_no_keyboard_state_gives_the_table_s_reason_and_how_the_key_was_sent() {
    let m = machine("key-no-state");
    let (port, asked) = runner(
        &[("/keyboard-state", Answer::new("404 Not Found", ""))],
        ok(),
    );
    let said = result_of(&m, &["press-key", "enter", "--platform", "ios"], port);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], reason_of("press-key"), "{said}");
    assert!(said["before"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "sentAs": "runner key" }),
        "{said}"
    );
    assert_eq!(pressed(&asked), 1);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn a_device_button_asks_for_no_keyboard_state() {
    let m = machine("key-button");
    let (port, asked) = runner(&[("/keyboard-state", state("connected", None))], ok());
    let said = result_of(&m, &["press-key", "home", "--platform", "ios"], port);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "sentAs": "device button" }),
        "{said}"
    );
    assert_eq!(asked.methods(), ["POST /press-key"]);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn the_software_keyboard_s_return_is_read_by_the_focus_around_it() {
    let m = machine("key-return");
    let moved = [
        state("not-connected", Some("field")),
        state("not-connected", None),
    ];
    let stayed = [state("not-connected", Some("field"))];
    let mut read = 0;
    for (states, verified) in [(&moved[..], true), (&stayed[..], false)] {
        let paths: Vec<(&str, Answer)> = states
            .iter()
            .map(|s| ("/keyboard-state", s.clone()))
            .collect();
        let (port, asked) = runner(&paths, ok());
        let said = result_of(&m, &["press-key", "return", "--platform", "ios"], port);
        assert_eq!(said["verified"], verified, "{said}");
        assert_eq!(
            said["before"],
            serde_json::json!({
                "focused": { "identifier": "field", "label": "field", "role": "textField" }
            }),
            "{said}"
        );
        assert_eq!(said["after"]["hardwareKeyboard"], "not-connected", "{said}");
        assert_eq!(said["after"]["sentAs"], "software keyboard", "{said}");
        if verified {
            assert!(said["after"]["focused"].is_null(), "{said}");
            assert!(said["why"].is_null(), "{said}");
        } else {
            assert_eq!(
                said["why"],
                "the focused element is the same before and after the key (the textField \
                 \"field\") after looking for 3 s; what else the key did is the app's state",
                "{said}"
            );
        }
        // focus that stayed is read again for the bound: only the first
        // read after the key is counted here
        let asked = asked.methods();
        assert!(asked.len() == 3 || !verified, "{asked:?}");
        assert_eq!(
            asked[..3],
            [
                "GET /keyboard-state",
                "POST /press-key",
                "GET /keyboard-state"
            ]
        );
        read += 1;
    }
    assert_eq!(read, 2);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn without_a_keyboard_a_hardware_key_is_refused_with_the_setting_to_turn_on() {
    let m = machine("key-refused");
    let mut refusals = 0;
    for key in ["tab", "escape", "up", "shift+tab", "cmd+a"] {
        let (port, asked) = runner(&[("/keyboard-state", state("not-connected", None))], ok());
        let said = refused(&m, key, port);
        assert!(
            said.contains(&format!(
                "`smix sim settings --device {UDID} hardware-keyboard=on`"
            )),
            "{key}: {said}"
        );
        assert!(
            said.contains("this simulator has no hardware keyboard connected"),
            "{key}: {said}"
        );
        assert_eq!(asked.methods(), ["GET /keyboard-state"], "{key}");
        refusals += 1;
    }
    assert_eq!(refusals, 5);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn with_a_keyboard_connected_the_key_is_the_host_s_to_press_and_the_runner_is_asked_for_none() {
    let m = machine("key-host");
    smix_lease::owners::keyboard::record_set(&m, UDID).expect("set on through smix");
    let mut asked_of_the_host = 0;
    for key in ["tab", "return", "shift+tab"] {
        let (port, asked) = runner(&[("/keyboard-state", state("connected", None))], ok());
        // no simulator has this UDID: the host's press fails, and says it was the host's
        let said = refused(&m, key, port);
        assert!(
            said.contains(&format!("on the hardware keyboard of {UDID}: ")),
            "{key}: {said}"
        );
        assert_eq!(pressed(&asked), 0, "{key}: {:?}", asked.methods());
        asked_of_the_host += 1;
    }
    assert_eq!(asked_of_the_host, 3);
    std::fs::remove_dir_all(&m).unwrap();
}

/// The device reports a keyboard and this machine's record has none set
/// for it: return is the software keyboard's, and tab is refused.
#[test]
fn a_keyboard_the_device_reports_and_this_machine_did_not_set_is_not_pressed() {
    let m = machine("key-not-set");
    let connected = || ("/keyboard-state", state("connected", Some("field")));
    let (port, asked) = runner(&[connected(), connected()], ok());
    let said = result_of(&m, &["press-key", "return", "--platform", "ios"], port);
    assert_eq!(said["after"]["sentAs"], "software keyboard", "{said}");
    assert_eq!(said["after"]["hardwareKeyboard"], "connected", "{said}");
    assert_eq!(said["after"]["hardwareKeyboardSet"], false, "{said}");
    assert_eq!(pressed(&asked), 1, "{:?}", asked.methods());

    let (port, asked) = runner(&[connected()], ok());
    let said = refused(&m, "tab", port);
    assert!(
        said.contains(
            "this simulator reports a connected hardware keyboard that was not set through smix"
        ),
        "{said}"
    );
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
    std::fs::remove_dir_all(&m).unwrap();
}

/// This machine's record says the keyboard was set on and the device
/// reports none: no key is pressed on either keyboard.
#[test]
fn a_keyboard_this_machine_set_and_the_device_no_longer_reports_stops_the_key() {
    let m = machine("key-mismatch");
    smix_lease::owners::keyboard::record_set(&m, UDID).expect("set on through smix");
    let mut stopped = 0;
    for key in ["return", "tab", "shift+tab"] {
        let (port, asked) = runner(&[("/keyboard-state", state("not-connected", None))], ok());
        let said = refused(&m, key, port);
        assert!(
            said.contains(&format!(
                "pressing {key}: a hardware keyboard was set on for this simulator through \
                 smix, and the device now reports none connected"
            )),
            "{key}: {said}"
        );
        assert!(
            said.contains(&format!(
                "Set it again with `smix sim settings --device {UDID} hardware-keyboard=on`"
            )),
            "{key}: {said}"
        );
        assert_eq!(asked.methods(), ["GET /keyboard-state"], "{key}");
        stopped += 1;
    }
    assert_eq!(stopped, 3);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn a_combination_on_android_goes_to_the_runner_s_combination_route() {
    let m = machine("key-combo-android");
    let (port, asked) = runner(&[], ok());
    let said = result_of(
        &m,
        &["press-key", "ctrl+shift+z", "--platform", "android"],
        port,
    );
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], reason_of("press-key"), "{said}");
    let requests = asked.lock().expect("log");
    let combos: Vec<&serde_json::Value> = requests
        .iter()
        .filter(|(path, _)| path == "/press-key-combo")
        .map(|(_, body)| body)
        .collect();
    assert_eq!(
        combos,
        [&serde_json::json!({ "key": "Z", "ctrl": true, "shift": true })]
    );
    drop(requests);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn a_connected_keyboard_is_not_kept_as_a_default_of_this_machine() {
    let m = machine("key-default");
    let asked = ["sim", "settings", "--default", "hardware-keyboard=on"];
    let out = smix(&m, &asked).output().expect("smix runs");
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    assert!(
        text(&out).contains(
            "hardware-keyboard is not kept as a default: a connected keyboard is a device's state"
        ),
        "{}",
        text(&out)
    );
    let read = ["sim", "settings", "--default", "--json"];
    let kept = smix(&m, &read).output().expect("smix runs");
    let kept: serde_json::Value = serde_json::from_slice(&kept.stdout).expect("the defaults");
    assert_eq!(kept["defaults"], serde_json::json!({}), "{kept}");
    std::fs::remove_dir_all(&m).unwrap();
}
