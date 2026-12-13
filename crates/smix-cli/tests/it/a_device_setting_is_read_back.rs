//! A command that sets something on a device reads it afterwards, and a
//! read that disagrees or fails is said by a command that still exits 0.
//!
//! `sim lock` on an emulator exited 1 when the keyguard had not come up in
//! five seconds, `sim wake` when the screen had not lit in two, and
//! `sim navigation` when the bar had not changed in ten: each had done what
//! it was asked, and a script could not tell that from a command that had
//! not been able to. `sim reverse` printed what it had asked adb for and
//! never read the list.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::{EMULATOR, executable};
use std::path::Path;

const RESULT_KEYS: [&str; 7] = ["after", "before", "device", "ok", "verb", "verified", "why"];

/// A stand-in `adb` that knows one emulator, takes every write, and answers
/// the reads named in `arms`: lines of a shell `case` over its arguments.
pub(super) fn adb_answering(dir: &Path, arms: &str) -> (String, std::path::PathBuf) {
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
             {arms}\n\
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

/// The result `smix sim <args> --json` printed against a stand-in adb
/// answering `arms`, having exited 0, and what adb was asked.
pub(super) fn result_with(tag: &str, arms: &str, args: &[&str]) -> (serde_json::Value, String) {
    let m = machine(tag);
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = adb_answering(bin.path(), arms);
    let mut line = vec!["sim"];
    line.extend(args);
    line.push("--json");
    let out = smix(&m, &line)
        .env("PATH", path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_DEVICE")
        .env("HOME", &m)
        .current_dir(bin.path())
        .output()
        .expect("smix runs");
    let asked = std::fs::read_to_string(bin.path().join("adb.log")).unwrap_or_default();
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` did what it was asked and did not exit 0: {}\nadb was asked:\n{asked}",
        text(&out)
    );
    let said = object(&out, &what);
    let mut keys: Vec<&str> = said
        .as_object()
        .expect("checked")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, RESULT_KEYS, "`{what}`: {said}");
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    assert_eq!(said["verb"], format!("sim {}", args[0]), "`{what}`: {said}");
    std::fs::remove_dir_all(&m).unwrap();
    (said, asked)
}

pub(super) fn emulator() -> serde_json::Value {
    serde_json::json!({ "id": EMULATOR, "kind": "emulator" })
}

pub(super) fn why(said: &serde_json::Value) -> &str {
    said["why"]
        .as_str()
        .unwrap_or_else(|| panic!("no reason: {said}"))
}

#[test]
fn a_screen_that_did_not_come_on_is_said_by_a_wake_that_exits_0() {
    let args = ["wake", "--device", EMULATOR];
    let (said, asked) = result_with(
        "wake-asleep",
        "*dumpsys*power*) echo '  mWakefulness=Asleep';;",
        &args,
    );
    assert!(
        asked.contains("KEYCODE_WAKEUP"),
        "the wake key was not sent:\n{asked}"
    );
    assert_eq!(said["device"], emulator(), "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert!(
        why(&said).contains("mWakefulness=Asleep"),
        "the reason does not say what was read: {said}"
    );
    assert!(said["after"].is_null(), "{said}");

    let (said, _) = result_with(
        "wake-awake",
        "*dumpsys*power*) echo '  mWakefulness=Awake';;",
        &args,
    );
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "screen": "on" }),
        "{said}"
    );

    let (said, _) = result_with(
        "wake-unread",
        "*dumpsys*power*) echo 'error: device offline' >&2; exit 1;;",
        &args,
    );
    assert_eq!(said["verified"], false, "{said}");
    assert!(
        why(&said).contains("device offline"),
        "the reason does not say why the read failed: {said}"
    );
}

#[test]
fn a_screen_still_on_is_said_by_a_lock_that_exits_0() {
    let args = ["lock", "--device", EMULATOR];
    let (said, asked) = result_with(
        "lock-awake",
        "*dumpsys*power*) echo '  mWakefulness=Awake';;",
        &args,
    );
    assert!(
        asked.contains("KEYCODE_SLEEP"),
        "the sleep key was not sent:\n{asked}"
    );
    assert_eq!(said["device"], emulator(), "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert!(
        why(&said).contains("the screen is still on"),
        "the reason does not say what was read: {said}"
    );

    let (said, _) = result_with(
        "lock-asleep",
        "*dumpsys*power*) echo '  mWakefulness=Asleep';;\n\
         *locksettings*get-disabled*) echo false;;\n\
         *dumpsys*window*) echo '  isKeyguardShowing=true';;",
        &args,
    );
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "screen": "off", "locked": true }),
        "{said}"
    );

    let (said, _) = result_with(
        "lock-no-lock-screen",
        "*dumpsys*power*) echo '  mWakefulness=Dozing';;\n\
         *locksettings*get-disabled*) echo true;;",
        &args,
    );
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "screen": "off", "locked": false }),
        "{said}"
    );
}

#[test]
fn a_reverse_port_is_read_from_the_device_s_list() {
    let open = ["reverse", "--device", EMULATOR, "8081", "--to", "9000"];
    let (said, asked) = result_with("reverse-missing", "*reverse*--list*) exit 0;;", &open);
    assert!(
        asked.contains("reverse tcp:8081 tcp:9000"),
        "the port was not opened:\n{asked}"
    );
    assert_eq!(said["device"], emulator(), "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        why(&said),
        "adb reverse --list does not show tcp:8081",
        "{said}"
    );
    assert_eq!(
        said["after"],
        serde_json::json!({ "open": [], "read": "forward-list" }),
        "{said}"
    );

    let listed = "*reverse*--list*) echo 'UsbFfs tcp:8081 tcp:9000';;";
    let (said, _) = result_with("reverse-listed", listed, &open);
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "open": [{ "devicePort": 8081, "hostPort": 9000 }], "read": "forward-list" }),
        "{said}"
    );

    let close = ["reverse", "--device", EMULATOR, "8081", "--remove"];
    let (said, _) = result_with("reverse-still", listed, &close);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        why(&said),
        "adb reverse --list still shows tcp:8081 -> tcp:9000",
        "{said}"
    );

    let (said, _) = result_with(
        "reverse-unread",
        "*reverse*--list*) echo 'error: device offline' >&2; exit 1;;",
        &close,
    );
    assert_eq!(said["verified"], false, "{said}");
    assert!(
        why(&said).contains("device offline"),
        "the reason does not say why the read failed: {said}"
    );
    assert!(said["after"].is_null(), "{said}");
}

#[test]
fn a_navigation_that_did_not_switch_is_said_by_a_command_that_exits_0() {
    let gesture = "*navigation_mode*) echo 2;;";
    let (said, asked) = result_with(
        "navigation-already",
        gesture,
        &["navigation", "--device", EMULATOR, "gesture"],
    );
    assert!(
        !asked.contains("overlay"),
        "a mode already in use was switched to:\n{asked}"
    );
    assert_eq!(said["device"], emulator(), "{said}");
    assert_eq!(said["verified"], true, "{said}");
    let now = serde_json::json!({ "navigation": "gesture" });
    assert_eq!(said["before"], now, "{said}");
    assert_eq!(said["after"], now, "{said}");

    // the setting goes on reading gesture for the ten seconds it is given
    let (said, asked) = result_with(
        "navigation-stays",
        gesture,
        &["navigation", "--device", EMULATOR, "three-button"],
    );
    assert!(
        asked.contains("overlay enable-exclusive"),
        "the switch was not sent:\n{asked}"
    );
    assert_eq!(said["verified"], false, "{said}");
    assert!(
        why(&said).contains("the setting reads gesture"),
        "the reason does not say what was read: {said}"
    );
    assert_eq!(said["before"], now, "{said}");
    assert!(said["after"].is_null(), "{said}");
}

/// The machine's defaults are a file, so the change is read from the file.
#[test]
fn defaults_written_are_read_from_their_file() {
    let m = machine("defaults");
    let run = |args: &[&str]| {
        let out = smix(&m, args).output().expect("smix runs");
        let what = format!("smix {}", args.join(" "));
        assert_eq!(out.status.code(), Some(0), "`{what}`: {}", text(&out));
        object(&out, &what)
    };
    let said = run(&["sim", "settings", "--default", "language=en", "--json"]);
    assert_eq!(
        said,
        serde_json::json!({
            "ok": true,
            "device": null,
            "verb": "sim settings",
            "before": { "defaults": {} },
            "after": { "defaults": { "language": "en" }, "read": "settings-store" },
            "verified": true,
            "why": null,
        })
    );
    // reading them changes nothing and prints them where it always did
    let said = run(&["sim", "settings", "--default", "--json"]);
    assert_eq!(
        said,
        serde_json::json!({ "ok": true, "defaults": { "language": "en" } })
    );
    std::fs::remove_dir_all(&m).unwrap();
}
