//! A reference nobody registered, that no platform tool of this machine
//! calls its own, is refused by every `sim` command in the words of
//! `smix sim resolve`.
//!
//! The kind of device used to be read before the device was resolved, and
//! an unknown reference reads as a simulator there, so a phone's serial
//! was refused as an iOS Simulator by each command simulators refuse.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::documented_flags_exist::help_for;
use std::collections::BTreeSet;

const UNREGISTERED: &str = "R5CX00FAKE01";

/// What each command is given besides the device, `P` for a payload file.
const LINES: [&str; 34] = [
    "boot",
    "shutdown",
    "delete",
    "erase",
    "repair",
    "posture open",
    "screenshot out.png",
    "launch --app a.b",
    "terminate --app a.b",
    "install P",
    "uninstall --app a.b",
    "clear-data --app a.b",
    "reverse 8081",
    "wake",
    "stay-awake on",
    "permission --app a.b camera grant",
    "push --app a.b --payload P",
    "lock",
    "notification list --app a.b",
    "notification tap --app a.b --index 0",
    "frontmost",
    "crashes",
    "log",
    "split --primary a.b",
    "openurl https://example.com",
    "accessibility",
    "navigation gesture",
    "orientation landscapeLeft",
    "keychain-reset",
    "locale ja_JP",
    "keyboard tab",
    "exec -- true",
    "settings",
    "settings appearance=dark",
];

/// The `sim` commands that act on no device, or answer from the books.
const ON_THE_BOOKS: [&str; 8] = [
    "allow-destructive",
    "budget",
    "create",
    "list",
    "register",
    "resolve",
    "revoke-destructive",
    "unregister",
];

fn typed(line: &str, payload: &str) -> Vec<String> {
    let mut words: Vec<String> = line
        .split(' ')
        .map(|w| if w == "P" { payload } else { w }.to_owned())
        .collect();
    let named = if words[0] == "notification" { 2 } else { 1 };
    words.splice(
        named..named,
        ["--device", UNREGISTERED, "--json"].map(str::to_owned),
    );
    words.insert(0, "sim".to_owned());
    words
}

#[test]
fn every_sim_command_refuses_it_as_sim_resolve_does() {
    let host = Host::with_adb(
        "unregistered-ref",
        "devices*) echo 'List of devices attached'; exit 0;;",
    );
    let dir = tempfile::tempdir().expect("a directory");
    let payload = dir.path().join("payload.json");
    std::fs::write(&payload, r#"{"aps":{"alert":"x"}}"#).expect("the payload is written");
    let payload = payload.to_str().expect("utf-8");

    let resolve = host.run(&["sim", "resolve", "--device", UNREGISTERED, "--json"]);
    assert_eq!(resolve.status.code(), Some(1), "{}", text(&resolve));
    let resolve = object(&resolve, "sim resolve");

    let mut wrong = Vec::new();
    // `delete` asks first who made the device, and `exec` prints no JSON
    for line in LINES
        .iter()
        .filter(|l| !["delete", "exec -- true"].contains(l))
    {
        let words = typed(line, payload);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let out = host.run(&words);
        let said: serde_json::Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| serde_json::Value::String(text(&out)));
        if out.status.code() != Some(1)
            || said["message"] != resolve["message"]
            || said["cause"] != resolve["cause"]
        {
            wrong.push(format!("sim {line} ({:?}): {}", out.status.code(), said));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} answered otherwise than sim resolve ({}):\n{}",
        wrong.len(),
        LINES.len() - 2,
        resolve["message"],
        wrong.join("\n")
    );

    let exec = host.run(&["sim", "exec", "--device", UNREGISTERED, "--", "true"]);
    assert_eq!(exec.status.code(), Some(1), "{}", text(&exec));
    let sentence = resolve["message"].as_str().expect("a message");
    assert!(text(&exec).contains(sentence), "{}", text(&exec));

    let delete = host.run(&["sim", "delete", "--device", UNREGISTERED]);
    assert_eq!(delete.status.code(), Some(1), "{}", text(&delete));
    let said = format!("{UNREGISTERED} was not made by `smix sim create`");
    assert!(text(&delete).contains(&said), "{}", text(&delete));
}

/// A command added later has to be in one of the two lists above.
#[test]
fn the_lines_above_name_every_sim_command() {
    let help = help_for(&["sim"]).expect("smix sim --help");
    let offered: BTreeSet<&str> = help
        .lines()
        .skip_while(|l| !l.starts_with("Commands:"))
        .skip(1)
        .take_while(|l| !l.trim().is_empty())
        .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|c| *c != "help")
        .collect();
    let named: BTreeSet<&str> = LINES
        .iter()
        .filter_map(|l| l.split(' ').next())
        .chain(ON_THE_BOOKS)
        .collect();
    assert_eq!(offered, named);
    assert_eq!(offered.len(), 40);
}
