//! A server on a machine whose registry has an Android phone. The only adb
//! writes down what it was asked and fails, so no phone is reached.

use super::server::Server;
use serde_json::json;
use smix_simctl::registry::SimRegistry;
use std::path::Path;
use tempfile::TempDir;

pub(super) const PHONE: &str = "R5CT0000FAKE";

/// Put the phone in the registry of `machine` as `alias`, and an adb there that
/// writes down what it is asked and fails.
pub(super) fn register(machine: &Path, alias: &str) {
    let phone = json!({"deviceName": "My phone", "kind": "physicalAndroid",
        "udid": PHONE, "runtime": "", "deviceType": ""});
    SimRegistry::register(
        &machine.join("devices"),
        alias,
        serde_json::from_value(phone).expect("a registry row"),
    )
    .expect("register in the test's machine directory");
    let tools = machine.join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).expect("an SDK");
    let asked = machine.join("asked");
    std::fs::write(&asked, "").expect("the record");
    let script = format!("#!/bin/sh\necho \"$*\" >> '{}'\nexit 1\n", asked.display());
    std::fs::write(tools.join("adb"), script).expect("the stand-in adb");
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(tools.join("adb"), runs).expect("runs");
}

/// A server bound to `udid`, in a machine directory with the phone in its
/// registry.
pub(super) fn bound_to(udid: &str) -> (Server, TempDir) {
    let machine = tempfile::tempdir().expect("test machine directory");
    register(machine.path(), "mcp-phone");
    let mut server = Server::from_command(
        Server::command()
            .env("ANDROID_ADB_SERVER_PORT", "1")
            .env("ANDROID_HOME", machine.path().join("sdk"))
            .env_remove("ANDROID_SDK_ROOT")
            .env("HOME", machine.path())
            .env("SMIX_MACHINE_DIR", machine.path())
            .env("SMIX_RUNNER_PORT", "1")
            .env("SMIX_UDID", udid)
            .stderr(std::process::Stdio::null()),
    );
    server.initialize();
    (server, machine)
}
