//! `smix_launch_app` and `smix_stop_app`, each run by the server against a
//! stand-in simulator and runner until it answers `verified: true`: the
//! answer says the app list was read at one look. A list that does not
//! bear the change out is an error, which says nothing of how it was read.

use super::plain_runner::{Answer, runner};
use super::server::Server;
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const APP: &str = "com.example.app";
const SIMULATOR: &str = "0A000000-0000-4000-8000-0000000005C3";

/// An `xcrun` with one booted simulator, whose app list gives the app the
/// pid column `pid`: a number when it runs, `-` when it does not.
fn xcrun(dir: &Path, pid: &str) {
    let devices = json!({"devices": {"com.apple.CoreSimulator.SimRuntime.iOS-26-5": [{
        "udid": SIMULATOR, "name": "stand-in phone", "state": "Booted", "isAvailable": true
    }]}});
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n\
         simctl\\ list\\ devices*) echo '{devices}';;\n\
         simctl\\ launch*) echo '{APP}: 4242';;\n\
         simctl\\ terminate*) ;;\n\
         simctl\\ spawn*launchctl\\ list*) \
         printf '%s\\t0\\t%s\\n' '{pid}' 'UIKitApplication:{APP}[ab12][rb-legacy]';;\n\
         *) exit 1;;\nesac\n"
    );
    let bin = dir.join("xcrun");
    std::fs::write(&bin, script).expect("the stand-in is written");
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).expect("made runnable");
}

/// The JSON-RPC reply to `tool` on the app, whose pid column is `pid`.
fn replied(tool: &str, pid: &str) -> Value {
    let dir = tempfile::tempdir().expect("a directory");
    xcrun(dir.path(), pid);
    let session = json!({"sessionId": "S1", "activatedOnce": true}).to_string();
    let (port, _) = runner(
        &[("/session/open", Answer::new("200 OK", session))],
        Answer::new("200 OK", r#"{"ok":true}"#),
    );
    let mut server = Server::start_with(&[
        ("PATH", format!("{}:/usr/bin:/bin", dir.path().display())),
        ("SMIX_MACHINE_DIR", dir.path().display().to_string()),
        ("SMIX_UDID", SIMULATOR.into()),
        ("SMIX_RUNNER_PORT", port.to_string()),
    ])
    .shaken();
    server.call(json!({
        "jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": { "name": tool, "arguments": { "bundleId": APP } }
    }))
}

/// The structured result of `tool` on the app, whose pid column is `pid`.
fn answered(tool: &str, pid: &str) -> Value {
    let said = replied(tool, pid);
    let fields = said["result"]["structuredContent"].clone();
    assert!(
        fields.is_object(),
        "{tool} gave no structured result: {said}"
    );
    fields
}

#[test]
fn a_verified_launch_and_a_verified_stop_say_read_once() {
    for (tool, pid) in [("smix_launch_app", "4242"), ("smix_stop_app", "-")] {
        let fields = answered(tool, pid);
        assert_eq!(fields["verified"], true, "{tool}: {fields}");
        assert_eq!(fields["readOnce"], true, "{tool}: {fields}");
    }
}

#[test]
fn a_launch_and_a_stop_the_list_does_not_bear_out_fail_and_do_not_say_read_once() {
    for (tool, pid, read) in [
        ("smix_launch_app", "-", false),
        ("smix_stop_app", "4242", true),
    ] {
        let said = replied(tool, pid);
        assert!(said.get("result").is_none(), "{tool}: {said}");
        let data = &said["error"]["data"];
        assert_eq!(data["ok"], false, "{tool}: {said}");
        assert_eq!(data["readOutcome"], "differs", "{tool}: {said}");
        assert_eq!(data["verb"], tool, "{tool}: {said}");
        assert_eq!(data["read"], read, "{tool}: {said}");
        assert!(data.get("readOnce").is_none(), "{tool}: {said}");
    }
}
