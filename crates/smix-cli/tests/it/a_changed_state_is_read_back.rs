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
    assert_eq!(count(|r| matches!(r, Readback::Read)), 51, "read back");
    assert_eq!(
        count(|r| matches!(r, Readback::Unread(_))),
        17,
        "never read back"
    );
    assert_eq!(
        count(|r| matches!(r, Readback::InPart(_))),
        3,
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

/// How many places under `src/` build a result from the constant `name`.
fn call_sites(src: &[(std::path::PathBuf, String)], name: &str) -> usize {
    let marker = format!("changes::{name}");
    src.iter()
        .filter(|(path, _)| !path.ends_with("outcome/changes.rs"))
        .map(|(_, text)| {
            let code = source_tree::code_only(text);
            code.match_indices(&marker)
                .filter(|(at, _)| code[at + marker.len()..].trim_start().starts_with('.'))
                .count()
        })
        .sum()
}

/// The rows no command prints through yet, [`HANDS_THROUGH`] aside.
fn not_printing() -> Vec<&'static Row> {
    let src = source_tree::files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), "rs");
    assert!(src.len() > 100, "only {} files read under src/", src.len());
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
                 nothing under src/ builds its result from `changes::{}`",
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
    let asked: [&[&str]; 5] = [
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
    assert_eq!(read, 5);
    std::fs::remove_dir_all(&m).unwrap();
}

/// The runner reads whether the screen moved when `back` is pressed, so
/// that one key is verified where the others are not.
#[test]
fn the_back_key_is_read_back() {
    let m = machine("back");
    let (port, _) = runner(&[], ok());
    let said = result_of(&m, &["press-key", "back", "--platform", "android"], port);
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}

fn window(width: u32, height: u32) -> Answer {
    Answer::new(
        "200 OK",
        serde_json::json!({ "ok": true, "widthDp": width, "heightDp": height }).to_string(),
    )
}

/// The window was resized and reads back at another size: the command did
/// what it was asked, and says what it read instead.
#[test]
fn a_value_that_reads_back_different_is_not_verified_and_not_a_failure() {
    let m = machine("differs");
    let args = ["window-size", "1024x768", "--platform", "android"];
    let (port, _) = runner(&[("/window-size", window(800, 600))], ok());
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

    let (port, _) = runner(&[("/window-size", window(1024, 768))], ok());
    let said = result_of(&m, &args, port);
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "widthDp": 1024, "heightDp": 768 }),
        "{said}"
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
