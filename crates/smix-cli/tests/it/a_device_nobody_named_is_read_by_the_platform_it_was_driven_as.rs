//! A runner reached by its port alone, on a port no ledger knows: the
//! result names no device, so the read-back that can be undone goes by the
//! platform the command drove as. A popup pressed with no platform said
//! either is read until it stays gone, since the port's own default says
//! nothing of the device.

use super::a_read_back_looks_until_the_bound::{looked_ms, popups};
use super::a_scope_is_taken_in_turn::{machine, smix};
use super::an_act_is_read_back::{ok, result_of, window};
use super::plain_runner::{Answer, runner};
use super::side_by_side::side_by_side;
use serde_json::Value;
use smix_sdk::looked::{Platform, ReadOnceAt, ReadRule};
use std::time::Duration;

const CAMERA: [(&str, &str); 1] = [("popup-1", "Allow camera?")];

/// `smix <args>` with `--platform <platform>` where one is said, against a
/// runner answering `paths` on a port that is in no ledger.
fn said(tag: &str, paths: &[(&str, Answer)], args: &[&str], platform: Option<&str>) -> Value {
    let m = machine(tag);
    let (port, _) = runner(paths, ok());
    let mut line = args.to_vec();
    line.extend(platform.iter().flat_map(|p| ["--platform", *p]));
    let said = result_of(&m, &line, port);
    assert!(said["device"].is_null(), "a device was named: {said}");
    said
}

/// The press of a popup read gone at every look after it.
fn popup_gone(tag: &str, platform: Option<&str>) -> Value {
    let paths = [
        ("/system-popups", popups(&CAMERA)),
        ("/system-popups", popups(&[])),
    ];
    let press = ["system-popup-action", "popup-1", "allow"];
    said(tag, &paths, &press, platform)
}

/// The press of a popup read gone at two looks and listed again after.
fn popup_back(tag: &str, platform: Option<&str>) -> Value {
    let paths = [
        ("/system-popups", popups(&CAMERA)),
        ("/system-popups", popups(&[])),
        ("/system-popups", popups(&[])),
        ("/system-popups", popups(&CAMERA)),
    ];
    let press = ["system-popup-action", "popup-1", "allow"];
    said(tag, &paths, &press, platform)
}

#[test]
fn a_popup_listed_again_is_not_verified_unless_it_is_known_to_be_on_ios() {
    let rows = [
        ("bare-back-android", Some("android")),
        ("bare-back-unsaid", None),
    ];
    side_by_side(&rows, |&(tag, platform)| {
        let said = popup_back(tag, platform);
        assert_eq!(said["verified"], false, "{platform:?}: {said}");
        assert!(said.get("readOnce").is_none(), "{platform:?}: {said}");
        let why = said["why"].as_str().expect("a reason");
        assert!(
            why.contains("did not stay so for 0.5 s") && why.ends_with("it is listed again"),
            "{platform:?}: {why}"
        );
    });
}

#[test]
fn a_popup_that_stays_gone_is_verified_with_the_flag_only_on_ios() {
    for (tag, platform) in [
        ("bare-gone-android", Some("android")),
        ("bare-gone-unsaid", None),
    ] {
        let said = popup_gone(tag, platform);
        assert_eq!(said["verified"], true, "{platform:?}: {said}");
        assert!(said.get("readOnce").is_none(), "{platform:?}: {said}");
        assert!(
            looked_ms(&said) >= Duration::from_millis(500),
            "{platform:?}: {said}"
        );
    }
    let ios = popup_gone("bare-gone-ios", Some("ios"));
    assert_eq!(ios["verified"], true, "{ios}");
    assert_eq!(ios["readOnce"], true, "{ios}");
}

fn no_keyboard() -> Answer {
    let bounds = serde_json::json!({"x": 0, "y": 0, "w": 1080, "h": 2340});
    let empty = serde_json::json!({
        "rawType": "hierarchy", "enabled": true, "selected": false, "hasFocus": false,
        "visible": true, "bounds": bounds, "children": []
    });
    Answer::new("200 OK", empty.to_string())
}

/// With no platform said a bare port is driven as iOS, and the result says
/// `readOnce` whichever device is there: both platforms read once.
#[test]
fn a_keyboard_read_gone_says_read_once_on_either_platform_and_with_none_said() {
    let rules = [Platform::Ios, Platform::Android].map(|on| ReadOnceAt::HideKeyboard.rule(on));
    assert_eq!(rules, [Some(ReadRule::Once); 2]);
    for (tag, platform) in [
        ("bare-hide-android", Some("android")),
        ("bare-hide-ios", Some("ios")),
        ("bare-hide-unsaid", None),
    ] {
        let paths = [("/tree", no_keyboard())];
        let said = said(tag, &paths, &["hide-keyboard"], platform);
        assert_eq!(said["verified"], true, "{platform:?}: {said}");
        assert_eq!(said["readOnce"], true, "{platform:?}: {said}");
    }
}

/// What an Android runner says it did is printed where a bare port is
/// driven as iOS: the words after `keyboard hidden` are the runner's.
#[test]
fn what_an_android_runner_did_to_the_keyboard_is_printed_on_a_bare_port() {
    let m = machine("bare-hide-said");
    let saw = "no keyboard was up at the first look, so no key was pressed";
    let answer = serde_json::json!({"ok": true, "status": "ok", "saw": saw, "readOnce": true});
    let hidden = Answer::new("200 OK", answer.to_string());
    let (port, _) = runner(
        &[("/hide-keyboard", hidden), ("/tree", no_keyboard())],
        ok(),
    );
    let out = smix(&m, &["hide-keyboard", "--runner-port", &port.to_string()])
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    let printed = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let first = format!("keyboard hidden — {saw}");
    assert_eq!(printed.lines().next(), Some(first.as_str()), "{out:?}");
}

#[test]
fn a_window_read_at_the_size_asked_for_says_read_once_on_android() {
    let paths = [("/window-size", window(true, 1024, 768))];
    let args = ["window-size", "1024x768"];
    let said = said("bare-window", &paths, &args, Some("android"));
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(said["readOnce"], true, "{said}");
}
