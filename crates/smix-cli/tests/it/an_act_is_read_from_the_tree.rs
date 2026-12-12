//! The act commands that are read back from the tree: a scroll, a fill, a
//! system popup, and a setting `adb` reads.

use super::a_fill_answers_once_the_field_has_settled::tap_lands_on_email;
use super::a_json_answer_is_one_object::object;
use super::a_read_back_looks_until_the_bound::looks_after;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::*;
use super::every_command_answers_in_json::{EMULATOR, executable};
use super::plain_runner::{Answer, runner};
use std::path::Path;

fn row(identifier: &str) -> serde_json::Value {
    serde_json::json!({
        "rawType": "android.widget.TextView", "identifier": identifier,
        "bounds": { "x": 0, "y": 1000, "w": 1080, "h": 200 },
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
    })
}

/// A scroll to an element is verified by the tree read after the last
/// swipe; a scroll to text found by OCR is not, since a text frame is only
/// ever the part of the text that is on screen.
#[test]
fn a_scroll_is_verified_by_the_tree_read_after_the_last_swipe() {
    let m = machine("scroll");
    let (port, asked) = android_runner(&[
        ("/tree", android_screen(serde_json::json!([row("row_1")]))),
        ("/tree", android_screen(serde_json::json!([row("row_9")]))),
        ("/swipe-once", ok()),
    ]);
    let args = [
        "scroll",
        "id:row_9",
        "--direction",
        "down",
        "--platform",
        "android",
    ];
    let said = result_of(&m, &args, port);
    let asked = asked.methods();
    let swiped = asked.iter().position(|a| a == "POST /swipe-once");
    let read = asked.iter().rposition(|a| a == "GET /tree");
    assert!(
        swiped.is_some() && swiped < read,
        "the screen was not read after the swipe: {asked:?}"
    );
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");

    let found = json(serde_json::json!({ "found": true, "frame": [0.4, 0.4, 0.2, 0.05] }));
    let (port, asked) = android_runner(&[
        ("/tree", android_screen(serde_json::json!([row("row_1")]))),
        ("/find-text-by-ocr", found),
    ]);
    let args = [
        "scroll",
        "ocrText:Total",
        "--direction",
        "down",
        "--platform",
        "android",
    ];
    let said = result_of(&m, &args, port);
    let asked = asked.methods();
    assert!(
        asked.contains(&"POST /find-text-by-ocr".to_string()),
        "the text was not looked for: {asked:?}"
    );
    assert_eq!(said["verified"], false, "{said}");
    assert!(
        said["why"].as_str().is_some_and(|w| w.contains("OCR")),
        "the reason does not say the target was found by OCR: {said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

fn tree(children: serde_json::Value) -> Answer {
    Answer::new(
        "200 OK",
        serde_json::json!({
            "rawType": "application", "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0}, "children": children
        })
        .to_string(),
    )
}

/// The keyboard was told to go and the screen could not be read afterwards:
/// that is not a keyboard seen to be gone.
#[test]
fn a_read_back_that_fails_is_not_taken_as_verified() {
    let m = machine("unreadable");
    let args = ["hide-keyboard", "--platform", "ios"];
    let unreadable = Answer::new("200 OK", r#"{"ok":true}"#);
    let keyboard = serde_json::json!([{
        "rawType": "keyboard", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0.0, "y": 500.0, "w": 400.0, "h": 300.0}, "children": []
    }]);
    let cases = [
        (unreadable, false, Some("could not be read")),
        (tree(keyboard), false, Some("keyboard was still")),
        (tree(serde_json::json!([])), true, None),
    ];
    let mut read = 0;
    for (after, verified, why) in cases {
        let (port, asked) = runner(&[("/tree", after), tap_lands_on_email()], ok());
        let said = result_of(&m, &args, port);
        let asked = asked.methods();
        let at = |what: &str| asked.iter().position(|a| a == what);
        assert!(
            at("POST /hide-keyboard") < at("GET /tree") && at("POST /hide-keyboard").is_some(),
            "the screen was not read after the keyboard was told to go: {asked:?}"
        );
        assert_eq!(said["verified"], verified, "{said}");
        match why {
            Some(part) => assert!(
                said["why"].as_str().is_some_and(|w| w.contains(part)),
                "the reason does not say `{part}`: {said}"
            ),
            None => assert!(said["why"].is_null(), "{said}"),
        }
        read += 1;
    }
    assert_eq!(read, 3);
    std::fs::remove_dir_all(&m).unwrap();
}

/// An iOS field as `/tree` gives it, under the label a `text:` selector names.
pub(super) fn field(more: serde_json::Value) -> Answer {
    let mut node = serde_json::json!({
        "rawType": "textField", "role": "textField", "label": "Email",
        "enabled": true, "selected": false, "hasFocus": true, "visible": true,
        "bounds": {"x": 20.0, "y": 100.0, "w": 360.0, "h": 40.0}, "children": []
    });
    let (Some(fields), Some(more)) = (node.as_object_mut(), more.as_object()) else {
        panic!("a node is an object");
    };
    fields.extend(more.clone());
    tree(serde_json::json!([node]))
}

/// What was typed is compared with the field read after the typing, and a
/// read that does not agree says what was read without guessing at why.
#[test]
fn a_fill_is_verified_by_the_field_read_after_typing() {
    let m = machine("fill");
    let args = ["fill", "text:Email", "--text", "ada", "--platform", "ios"];
    let label = serde_json::json!({
        "rawType": "staticText", "role": "staticText", "value": "Email address"
    });
    let hint = serde_json::json!({ "value": "Email", "placeholderValue": "Email" });
    let cases = [
        (field(serde_json::json!({ "value": "ada" })), None, 3),
        (
            field(serde_json::json!({ "value": "ad" })),
            Some("2 characters"),
            2,
        ),
        (field(label), Some("not an input field"), 13),
        (field(hint), Some("placeholder"), 0),
    ];
    let mut read = 0;
    for (after, why, chars) in cases {
        let (port, asked) = runner(&[("/tree", after), tap_lands_on_email()], ok());
        let said = result_of(&m, &args, port);
        let asked = asked.methods();
        let looks = looks_after(&asked, "POST /fill", "GET /tree");
        assert!(
            looks > 0,
            "the field was not read after the typing: {asked:?}"
        );
        assert_eq!(said["verified"], why.is_none(), "{said}");
        assert_eq!(
            said["after"],
            serde_json::json!({ "chars": chars }),
            "{said}"
        );
        match why {
            Some(part) => {
                let said_why = said["why"].as_str().expect("a reason");
                assert!(
                    said_why.contains(part),
                    "the reason does not say `{part}`: {said_why}"
                );
                assert!(
                    !said_why.contains("may have"),
                    "the reason guesses at what the app did: {said_why}"
                );
            }
            None => assert!(said["why"].is_null(), "{said}"),
        }
        read += 1;
    }
    assert_eq!(read, 4);
    std::fs::remove_dir_all(&m).unwrap();
}

fn popups(listed: &[(&str, &str)]) -> Answer {
    let popups: Vec<serde_json::Value> = listed
        .iter()
        .map(|(id, title)| {
            serde_json::json!({
                "id": id, "type": "alert", "source": "springboard", "title": title,
                "buttons": [{ "id": "allow", "label": "Allow", "role": "default" }],
            })
        })
        .collect();
    json(serde_json::json!({ "popups": popups }))
}

/// A popup is gone when no popup listed after the press carries its title:
/// an id is a place in the list, and another popup coming in front moves
/// the pressed one to another id without its having gone.
#[test]
fn a_popup_is_verified_gone_by_the_list_read_after_the_press() {
    let m = machine("popup");
    let args = ["system-popup-action", "popup-1", "allow"];
    let camera = ("popup-1", "Allow camera?");
    let cases = [
        (popups(&[]), None),
        (
            popups(&[("popup-1", "Allow location?"), ("popup-2", "Allow camera?")]),
            Some("still listed"),
        ),
    ];
    let mut read = 0;
    for (after, why) in cases {
        let (port, asked) = runner(
            &[
                ("/system-popups", popups(&[camera])),
                ("/system-popups", after),
            ],
            ok(),
        );
        let said = result_of(&m, &args, port);
        let asked = asked.methods();
        let pressed = asked.iter().position(|a| a == "POST /system-popup-action");
        let listed = asked.iter().rposition(|a| a == "GET /system-popups");
        assert!(
            pressed.is_some() && pressed < listed,
            "the popups were not listed after the press: {asked:?}"
        );
        assert_eq!(
            said["before"],
            serde_json::json!({ "popups": ["popup-1"] }),
            "{said}"
        );
        assert_eq!(said["verified"], why.is_none(), "{said}");
        match why {
            Some(part) => assert!(
                said["why"].as_str().is_some_and(|w| w.contains(part)),
                "the reason does not say `{part}`: {said}"
            ),
            None => assert!(said["why"].is_null(), "{said}"),
        }
        read += 1;
    }
    assert_eq!(read, 2);

    // the list could not be read before the press: the button is pressed all the same
    let unreadable = Answer::new(
        "500 Internal Server Error",
        r#"{"ok":false,"error":"busy"}"#,
    );
    let (port, asked) = runner(
        &[
            ("/system-popups", unreadable),
            ("/system-popups", popups(&[])),
        ],
        ok(),
    );
    let said = result_of(&m, &args, port);
    assert!(
        asked
            .methods()
            .contains(&"POST /system-popup-action".to_string()),
        "the button was not pressed: {:?}",
        asked.methods()
    );
    assert!(said["before"].is_null(), "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert!(
        said["why"].as_str().is_some_and(|w| w.contains("before")),
        "the reason does not name the read that failed: {said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

/// A stand-in `adb` that knows one emulator, takes every write, and answers
/// `settings get global stay_on_while_plugged_in` with `read`: a line of
/// shell that prints the value or fails.
pub(super) fn adb_reading_stay_awake(dir: &Path, read: &str) -> (String, std::path::PathBuf) {
    let sdk = dir.join("sdk");
    let tools = sdk.join("platform-tools");
    std::fs::create_dir_all(&tools).expect("the temp dir is writable");
    executable(
        &tools.join("adb"),
        &format!(
            "#!/bin/sh\n\
             echo \"$*\" >> '{log}'\n\
             case \"$*\" in\n\
             devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;\n\
             *stay_on_while_plugged_in*) {read};;\n\
             *) exit 0;;\n\
             esac\n",
            log = dir.join("adb.log").display()
        ),
    );
    let path = format!(
        "{}:{}",
        tools.display(),
        std::env::var("PATH").expect("PATH is set")
    );
    (path, sdk)
}

/// A setting written through adb and read back with another value, or not
/// read back at all, is reported as unverified by a command that succeeded.
#[test]
fn a_setting_adb_reads_back_different_is_not_verified() {
    let cases = [
        ("echo 0", Some("0")),
        ("echo 'error: device offline' >&2; exit 1", None),
    ];
    let mut read = 0;
    for (answer, names) in cases {
        let m = machine("stay-awake");
        let bin = tempfile::tempdir().expect("a temp dir is available in tests");
        let (path, sdk) = adb_reading_stay_awake(bin.path(), answer);
        let args = ["sim", "stay-awake", "--device", EMULATOR, "on", "--json"];
        let out = smix(&m, &args)
            .env("PATH", path)
            .env("ANDROID_HOME", &sdk)
            .env_remove("ANDROID_SDK_ROOT")
            .env("HOME", &m)
            .current_dir(bin.path())
            .output()
            .expect("smix runs");
        let asked = std::fs::read_to_string(bin.path().join("adb.log")).unwrap_or_default();
        assert_eq!(
            out.status.code(),
            Some(0),
            "the setting was written and the command did not exit 0: {}\nadb was asked:\n{asked}",
            text(&out)
        );
        let said = object(&out, "smix sim stay-awake --json");
        assert!(
            said.get("verified").is_some(),
            "`smix sim stay-awake` changes state and its result has no `verified`: {said}"
        );
        assert_eq!(said["ok"], true, "{said}");
        assert_eq!(said["verb"], "sim stay-awake", "{said}");
        assert_eq!(
            said["device"],
            serde_json::json!({ "id": EMULATOR, "kind": "emulator" }),
            "{said}"
        );
        assert_eq!(said["verified"], false, "{said}");
        let why = said["why"].as_str().expect("a reason");
        match names {
            Some(value) => assert!(
                why.contains(value),
                "the reason does not name the value read ({value}): {why}"
            ),
            None => assert!(
                why.contains("device offline"),
                "the reason does not say why the read failed: {why}"
            ),
        }
        read += 1;
        std::fs::remove_dir_all(&m).unwrap();
    }
    assert_eq!(read, 2);
}
