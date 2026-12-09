//! A command that changes state says whether the change was read back.
//!
//! `fill` printed `filled` once the runner had typed, `sim settings` printed
//! the value it had been asked to set, and a script could not tell a change
//! that was read back from one that was only sent. Every such command now
//! prints one result with `verified` in it, and a command that cannot read
//! what it changed says `verified: false` and why, instead of leaving the
//! reader to assume.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::{EMULATOR, executable};
use super::one_name_per_meaning::{has_long, leaves};
use super::plain_runner::{Answer, runner};
use super::source_tree;
use std::path::Path;

#[allow(
    dead_code,
    reason = "the binary prints through each constant; this reads the rows"
)]
#[path = "../../src/outcome/changes.rs"]
pub(super) mod changes;
#[path = "result_call_sites.rs"]
mod result_call_sites;

use changes::{ALL, Readback, Row};

/// The commands of the act family: the ones that touch, type and gesture
/// through a runner.
const ACT: [&str; 13] = [
    "drag",
    "fill",
    "hide-keyboard",
    "hover",
    "long-press",
    "pinch",
    "press-key",
    "rotate-crown",
    "scroll",
    "swipe",
    "system-popup-action",
    "tap",
    "window-size",
];

/// The one command that changes state and cannot print a result: it hands
/// through what simctl prints.
const HANDS_THROUGH: &str = "sim exec";

#[test]
fn the_table_names_every_command_that_changes_state_once() {
    assert_eq!(ALL.len(), 71, "commands that change state");
    let count = |want: fn(&Readback) -> bool| ALL.iter().filter(|r| want(&r.readback)).count();
    assert_eq!(count(|r| matches!(r, Readback::Read)), 50, "read back");
    assert_eq!(
        count(|r| matches!(r, Readback::Unread(_))),
        17,
        "never read back"
    );
    assert_eq!(
        count(|r| matches!(r, Readback::InPart(_))),
        4,
        "read back in some cases"
    );
    for pair in ALL.windows(2) {
        assert!(
            pair[0].verb < pair[1].verb,
            "`{}` is not after `{}`: a command is listed twice or out of order",
            pair[1].verb,
            pair[0].verb
        );
    }
    let leaves = leaves();
    let mut without_json = Vec::new();
    for row in ALL {
        assert_eq!(
            row.name,
            row.verb.to_uppercase().replace([' ', '-'], "_"),
            "the constant of `smix {}`",
            row.verb
        );
        let (_, help) = leaves
            .iter()
            .find(|(path, _)| path.join(" ") == row.verb)
            .unwrap_or_else(|| panic!("`smix {}` is in the table and is not a command", row.verb));
        if !has_long(help, "json") {
            without_json.push(row.verb);
        }
        if let Readback::Unread(why) | Readback::InPart(why) = row.readback {
            assert!(!why.is_empty(), "`smix {}` gives no reason", row.verb);
        }
    }
    assert_eq!(without_json, [HANDS_THROUGH]);
}

/// The rows no command prints through yet, [`HANDS_THROUGH`] aside.
fn not_printing() -> Vec<&'static Row> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = source_tree::files(&root, "rs");
    assert!(src.len() > 100, "only {} files read under src/", src.len());
    let call_sites = |src, name| result_call_sites::in_tree(&root, src, name);
    assert_eq!(
        call_sites(&src, "SIM_EXEC"),
        0,
        "`smix {HANDS_THROUGH}` takes no --json and has no result to print"
    );
    ALL.iter()
        .filter(|row| row.verb != HANDS_THROUGH)
        .filter(|row| call_sites(&src, row.name) == 0)
        .collect()
}

fn said_missing(rows: &[&Row]) -> String {
    rows.iter()
        .map(|row| {
            format!(
                "`smix {}` changes state and does not print through the result type: \
                 no command code under src/ builds a result from `changes::{}` and prints it",
                row.verb, row.name
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_command_that_changes_state_prints_through_the_one_result_type() {
    let missing = not_printing();
    assert!(missing.is_empty(), "{}", said_missing(&missing));
    assert_eq!(ALL.len() - missing.len(), 71);
}

#[test]
fn the_act_family_prints_through_the_one_result_type() {
    let listed = ACT
        .iter()
        .filter(|verb| ALL.iter().any(|row| row.verb == **verb))
        .count();
    assert_eq!(listed, 13, "act commands in the table");
    let missing: Vec<&Row> = not_printing()
        .into_iter()
        .filter(|row| ACT.contains(&row.verb))
        .collect();
    assert!(missing.is_empty(), "{}", said_missing(&missing));
}

const RESULT_KEYS: [&str; 7] = ["after", "before", "device", "ok", "verb", "verified", "why"];

/// The result `smix <args> --json` printed, having exited 0.
fn result_of(m: &Path, args: &[&str], port: u16) -> serde_json::Value {
    let port = port.to_string();
    let mut line = args.to_vec();
    line.extend(["--runner-port", &port, "--json"]);
    let out = smix(m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` did what it was asked and did not exit 0: {}",
        text(&out)
    );
    let said = object(&out, &what);
    assert!(
        said.get("verified").is_some(),
        "`{what}` changes state and its result has no `verified`: {said}"
    );
    let mut keys: Vec<&str> = said
        .as_object()
        .expect("checked")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, RESULT_KEYS, "`{what}`: {said}");
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    assert_eq!(said["verb"], args[0], "`{what}`: {said}");
    said
}

fn ok() -> Answer {
    Answer::new("200 OK", r#"{"ok":true}"#)
}

fn reason_of(verb: &str) -> &'static str {
    let row = ALL
        .iter()
        .find(|row| row.verb == verb)
        .unwrap_or_else(|| panic!("`{verb}` is not in the table"));
    match row.readback {
        Readback::Unread(why) | Readback::InPart(why) => why,
        Readback::Read => panic!("`{verb}` is read back and has no reason"),
    }
}

/// A gesture that names nothing to read, on a runner that takes it, says
/// the table's sentence and nothing of its own.
#[test]
fn a_change_that_cannot_be_read_says_the_table_s_reason() {
    let m = machine("unread");
    let asked: [&[&str]; 6] = [
        &["hover", "--away", "--platform", "android"],
        &["swipe", "--direction", "up", "--platform", "ios"],
        &[
            "pinch",
            "point:50%,50%",
            "--from",
            "1",
            "--to",
            "2",
            "--platform",
            "ios",
        ],
        &["rotate-crown", "1", "--platform", "ios"],
        &[
            "drag",
            "point:20%,50%",
            "point:80%,50%",
            "--platform",
            "android",
        ],
        &["press-key", "enter", "--platform", "ios"],
    ];
    let mut read = 0;
    for args in asked {
        let (port, _) = runner(&[], ok());
        let said = result_of(&m, args, port);
        assert_eq!(said["verified"], false, "{args:?}: {said}");
        assert_eq!(said["why"], reason_of(args[0]), "{args:?}: {said}");
        for null in ["device", "before", "after"] {
            assert!(said[null].is_null(), "{args:?} `{null}`: {said}");
        }
        read += 1;
    }
    assert_eq!(read, 6);
    std::fs::remove_dir_all(&m).unwrap();
}

/// A command addressed by its runner's port alone still acts on a device:
/// the one whose ledger records a running runner on that port.
#[test]
fn a_command_addressed_by_port_names_the_device_whose_runner_is_on_it() {
    let m = machine("by-port");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = adb_reading_stay_awake(bin.path(), "echo 1");
    let (port, _) = runner(&[], ok());
    let me = serde_json::to_value(smix_lease::store::identify_self()).expect("an identity");
    let ledger = serde_json::json!({
        "deviceId": EMULATOR,
        "holder": me,
        "acquiredAt": "2020-01-01T00:00:00+00:00",
        "heartbeatAt": "2020-01-01T00:00:00+00:00",
        "resources": [
            { "kind": "androidRunner", "port": port, "serial": EMULATOR, "proc": me },
        ],
    });
    std::fs::create_dir_all(m.join("leases")).expect("the machine dir is writable");
    std::fs::write(
        m.join("leases").join(format!("{EMULATOR}.json")),
        ledger.to_string(),
    )
    .expect("the machine dir is writable");
    let port = port.to_string();
    let args = [
        "swipe",
        "--direction",
        "up",
        "--platform",
        "android",
        "--runner-port",
        &port,
        "--json",
    ];
    let out = smix(&m, &args)
        .env("PATH", path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .env("HOME", &m)
        .current_dir(bin.path())
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "smix swipe --runner-port --json");
    assert_eq!(
        said["device"],
        serde_json::json!({ "id": EMULATOR, "kind": "emulator" }),
        "the ledger records a running runner for {EMULATOR} on port {port}: {said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

fn settled(by: Option<&str>) -> Answer {
    let mut said = serde_json::json!({ "ok": true });
    if let Some(by) = by {
        said["settledBy"] = by.into();
    }
    Answer::new("200 OK", said.to_string())
}

/// A back press is verified when the runner read another screen after it.
/// A runner that waited without looking, or did not say what decided,
/// answers `ok` all the same, and that is not a screen seen to change.
#[test]
fn the_back_key_is_read_back() {
    let m = machine("back");
    let cases = [
        (Some("screenChanged"), "android", None),
        (Some("titleChanged"), "ios", None),
        (Some("sustainedAbsence"), "ios", Some("sustainedAbsence")),
        (Some("noIdentity"), "ios", Some("noIdentity")),
        (None, "ios", Some("did not say")),
        (None, "android", Some("did not say")),
    ];
    let mut read = 0;
    for (by, platform, why) in cases {
        let (port, asked) = runner(&[("/back", settled(by))], ok());
        let said = result_of(&m, &["press-key", "back", "--platform", platform], port);
        let asked = asked.methods();
        assert!(
            asked.contains(&"POST /back".to_string()),
            "{by:?} on {platform}: back was not pressed: {asked:?}"
        );
        assert_eq!(
            said["verified"],
            why.is_none(),
            "{by:?} on {platform}: {said}"
        );
        match why {
            Some(part) => assert!(
                said["why"].as_str().is_some_and(|w| w.contains(part)),
                "{by:?} on {platform}: the reason does not say `{part}`: {said}"
            ),
            None => assert!(said["why"].is_null(), "{by:?} on {platform}: {said}"),
        }
        read += 1;
    }
    assert_eq!(read, 6);
    std::fs::remove_dir_all(&m).unwrap();
}

/// What the Android runner answers a resize with: the size the window reads
/// back at in dp, and whether that is, to the pixel, the size it set.
fn window(ok: bool, width: u32, height: u32) -> Answer {
    Answer::new(
        "200 OK",
        serde_json::json!({ "ok": ok, "widthDp": width, "heightDp": height }).to_string(),
    )
}

/// The window was resized and reads back at another size: the command did
/// what it was asked, and says what it read instead.
#[test]
fn a_value_that_reads_back_different_is_not_verified_and_not_a_failure() {
    let m = machine("differs");
    let args = ["window-size", "1024x768", "--platform", "android"];
    let (port, _) = runner(&[("/window-size", window(false, 800, 600))], ok());
    let said = result_of(&m, &args, port);
    assert_eq!(said["verified"], false, "{said}");
    let why = said["why"].as_str().expect("a reason");
    assert!(
        why.contains("800x600"),
        "the reason does not name the size read: {why}"
    );
    assert_eq!(
        said["after"],
        serde_json::json!({ "widthDp": 800, "heightDp": 600 }),
        "{said}"
    );

    let (port, _) = runner(&[("/window-size", window(true, 1024, 768))], ok());
    let said = result_of(&m, &args, port);
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "widthDp": 1024, "heightDp": 768 }),
        "{said}"
    );

    // a pixel off rounds to the same dp: the runner compared pixels and said no
    let (port, _) = runner(&[("/window-size", window(false, 1024, 768))], ok());
    let said = result_of(&m, &args, port);
    assert_eq!(said["verified"], false, "{said}");
    let why = said["why"].as_str().expect("a reason");
    assert!(
        why.contains("pixel"),
        "the reason does not say the sizes differ in pixels: {why}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

fn json(body: serde_json::Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

/// What a runner answers on a route it does not serve.
fn absent() -> Answer {
    Answer::new("404 Not Found", r#"{"ok":false}"#)
}

const BUTTON: &str = "btn_go";

/// An Android screen as the accessibility reader gives it: one app window
/// holding `children`.
fn android_screen(children: serde_json::Value) -> Answer {
    let whole = serde_json::json!({ "x": 0, "y": 0, "w": 1080, "h": 2340 });
    let node = |raw: &str| {
        serde_json::json!({
            "rawType": raw, "bounds": whole, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
        })
    };
    let mut window = node("android.widget.FrameLayout");
    window["window"] =
        serde_json::json!({ "package": "jp.example.app", "kind": "application", "focused": true });
    window["children"] = children;
    let mut root = node("hierarchy");
    root["children"] = serde_json::json!([window]);
    json(root)
}

fn button() -> serde_json::Value {
    serde_json::json!({
        "rawType": "android.widget.Button", "identifier": BUTTON,
        "bounds": { "x": 440, "y": 1100, "w": 200, "h": 140 },
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
    })
}

/// An Android runner with no probe: its display, and each of `paths`.
fn android_runner(paths: &[(&str, Answer)]) -> (u16, super::plain_runner::Asked) {
    let display = json(serde_json::json!({
        "width": 1080, "height": 2340, "pixelsPerPoint": 2.625
    }));
    let mut all = vec![("/display", display)];
    all.extend(paths.iter().cloned());
    runner(&all, absent())
}

/// What the runner says a touch was delivered to: every element under the
/// point, read after the touch went in.
fn delivered_to(identifier: &str, uncertain: Option<&str>) -> Answer {
    let mut said = serde_json::json!({
        "ok": true,
        "chain": [{
            "identifier": identifier, "label": "",
            "frame": { "x": 440, "y": 1100, "w": 200, "h": 140 },
        }],
        "complete": true, "reader": "accessibility", "x": 540, "y": 1170,
    });
    if let Some(why) = uncertain {
        said["uncertain"] = why.into();
    }
    json(said)
}

/// A touch is verified by what the runner says it was delivered to, and a
/// delivery the runner could not be sure of is not a touch seen to land.
#[test]
fn a_touch_is_verified_by_what_it_was_delivered_to() {
    let m = machine("touch");
    let target = format!("id:{BUTTON}");
    let commands: [(&[&str], &str); 2] = [
        (&["tap", &target], "/tap-at-norm-coord"),
        (
            &["long-press", &target, "--duration-ms", "300"],
            "/long-press-at-norm-coord",
        ),
    ];
    let cases = [
        (delivered_to(BUTTON, None), None),
        (
            delivered_to("player_overlay", Some("a view decides for itself")),
            Some("player_overlay"),
        ),
    ];
    let mut read = 0;
    for (args, route) in commands {
        for (delivered, why) in &cases {
            let (port, asked) = android_runner(&[
                ("/tree", android_screen(serde_json::json!([button()]))),
                (route, delivered.clone()),
            ]);
            let mut line = args.to_vec();
            line.extend(["--platform", "android"]);
            let said = result_of(&m, &line, port);
            let asked = asked.methods();
            assert!(
                asked.contains(&format!("POST {route}")),
                "{args:?}: the touch was not sent: {asked:?}"
            );
            assert_eq!(said["verified"], why.is_none(), "{args:?}: {said}");
            match why {
                Some(part) => assert!(
                    said["why"].as_str().is_some_and(|w| w.contains(part)),
                    "{args:?}: the reason does not name `{part}`: {said}"
                ),
                None => assert!(said["why"].is_null(), "{args:?}: {said}"),
            }
            read += 1;
        }
    }
    assert_eq!(read, 4);
    std::fs::remove_dir_all(&m).unwrap();
}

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
        (tree(keyboard), false, Some("keyboard is still")),
        (tree(serde_json::json!([])), true, None),
    ];
    let mut read = 0;
    for (after, verified, why) in cases {
        let (port, asked) = runner(&[("/tree", after)], ok());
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
fn field(more: serde_json::Value) -> Answer {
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
        let (port, asked) = runner(&[("/tree", after)], ok());
        let said = result_of(&m, &args, port);
        let asked = asked.methods();
        let at = |what: &str| asked.iter().position(|a| a == what);
        assert!(
            at("POST /fill").is_some() && at("POST /fill") < at("GET /tree"),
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
fn adb_reading_stay_awake(dir: &Path, read: &str) -> (String, std::path::PathBuf) {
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

/// The `sim` commands that set something on a device.
const SET_ON_A_DEVICE: [&str; 14] = [
    "sim accessibility",
    "sim keyboard",
    "sim keychain-reset",
    "sim locale",
    "sim lock",
    "sim navigation",
    "sim orientation",
    "sim permission",
    "sim posture",
    "sim reverse",
    "sim settings",
    "sim split",
    "sim stay-awake",
    "sim wake",
];

#[test]
fn the_commands_that_set_something_on_a_device_print_through_the_one_result_type() {
    let listed = SET_ON_A_DEVICE
        .iter()
        .filter(|verb| ALL.iter().any(|row| row.verb == **verb))
        .count();
    assert_eq!(listed, 14, "device-setting commands in the table");
    let missing: Vec<&Row> = not_printing()
        .into_iter()
        .filter(|row| SET_ON_A_DEVICE.contains(&row.verb))
        .collect();
    assert!(missing.is_empty(), "{}", said_missing(&missing));
}

/// The commands that change what this machine holds and are neither a
/// `sim` command nor a touch: runners, capsules, recordings, leases, the
/// teardowns, and the ones that only write a file.
const HOST: [&str; 26] = [
    "annotate",
    "authoring capture-taps",
    "authoring capture-tree",
    "authoring generate",
    "authoring propose",
    "authoring sample-tree",
    "capsule down",
    "capsule up",
    "cleanup",
    "down",
    "lease acquire",
    "lease claim",
    "lease migrate",
    "lease prune",
    "lease reconcile",
    "lease release",
    "lease renew",
    "lease scope",
    "migrate",
    "record start",
    "record stop",
    "runner cycle",
    "runner down",
    "runner install",
    "runner uninstall",
    "runner up",
];

#[test]
fn the_host_family_prints_through_the_one_result_type() {
    let listed = HOST
        .iter()
        .filter(|verb| ALL.iter().any(|row| row.verb == **verb))
        .count();
    assert_eq!(listed, 26, "host commands in the table");
    // with the act family and `sim …`, every row of the table
    let neither = ALL
        .iter()
        .filter(|row| !HOST.contains(&row.verb) && !ACT.contains(&row.verb))
        .filter(|row| !row.verb.starts_with("sim "))
        .map(|row| row.verb)
        .collect::<Vec<_>>();
    assert_eq!(neither, [""; 0], "rows no family has");
    let missing: Vec<&Row> = not_printing()
        .into_iter()
        .filter(|row| HOST.contains(&row.verb))
        .collect();
    assert!(missing.is_empty(), "{}", said_missing(&missing));
}

/// The table's reason for a command that is not read back, for the test
/// files that hold one family's commands to it.
pub(super) fn table_reason(verb: &str) -> &'static str {
    reason_of(verb)
}
