//! `smix fill` of a text that stands in smix's own words for the key-events
//! option: the hint is the command line's, with that text masked in it, and
//! never another surface's left over because the mask hid it.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{android_runner, android_screen, delivered_to, json, ok};
use super::an_act_is_read_from_the_tree::{field, tap_lands_on_email};
use super::plain_runner::runner;
use serde_json::{Value, json as value};

/// The hint of a fill of `typed`, declared a secret or not, refused for the focus.
fn hint_of(platform: &str, typed: &str, secret: bool) -> String {
    let refusal = value!({
        "ok": false, "error": "focus_not_in_target", "tappedTakesText": true, "waitedMs": 6000,
        "focused": { "identifier": "other", "type": "textField", "frame": [0.0, 0.0, 1.0, 1.0] },
    });
    let (port, _asked) = if platform == "android" {
        let screen = android_screen(value!([{
            "rawType": "android.widget.EditText", "role": "textField", "identifier": "email",
            "label": "Email", "enabled": true, "selected": false, "hasFocus": true,
            "visible": true, "bounds": { "x": 30, "y": 200, "w": 500, "h": 80 },
        }]));
        android_runner(&[
            ("/tree", screen),
            ("/tap-at-norm-coord", delivered_to("email", None)),
            ("/clear-text", json(refusal)),
        ])
    } else {
        let paths = [
            ("/tree", field(value!({}))),
            tap_lands_on_email(),
            ("/fill", json(refusal)),
        ];
        runner(&paths, ok())
    };
    let port = port.to_string();
    let m = machine("hint-masked");
    let given: &[&str] = if secret {
        &["--text-env", "TYPED"]
    } else {
        &["--text", typed]
    };
    let line = [
        &[
            "fill",
            "text:Email",
            "--platform",
            platform,
            "--runner-port",
            &port,
            "--json",
        ],
        given,
    ]
    .concat();
    let out = smix(&m, &line)
        .env_remove("SMIX_DEVICE")
        .env("TYPED", typed)
        .output()
        .expect("smix runs");
    std::fs::remove_dir_all(&m).expect("the test's own machine directory");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let failure: Value = object(&out, "fill");
    failure["hint"].as_str().expect("a hint").to_string()
}

#[test]
fn the_flag_is_named_whatever_was_typed() {
    let mut walked = 0;
    for (typed, named) in [
        ("hello", "pass --force-key-events: the keys are then sent"),
        ("pass", "*** --force-key-events: the keys are then sent"),
        ("force", "pass --***-key-events: the keys are then sent"),
        ("events", "pass --force-key-***: the keys are then sent"),
    ] {
        for secret in [false, true] {
            let ios = hint_of("ios", typed, secret);
            assert_eq!(ios.matches(named).count(), 1, "{typed} {secret}: {ios}");
            assert!(ios.ends_with("old text may remain."), "{ios}");

            let android = hint_of("android", typed, secret);
            assert!(android.contains("covers the field"), "{android}");
            assert!(android.ends_with("still loading."), "{android}");
            walked += 1;
        }
    }
    assert_eq!(walked, 8);
}
