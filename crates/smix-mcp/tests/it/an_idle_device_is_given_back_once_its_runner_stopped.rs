//! A device with no command for a while is given back. The session says so
//! only once the runner has stopped; while it has not, the device stays bound
//! and the stop is not tried again at every look.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::bound_runner::a_closed_port;
use super::server::Server;
use serde_json::json;
use std::path::Path;
use std::time::{Duration, Instant};

const SIM: &str = "00000000-0000-4000-8000-0000000006C1";

fn idling(machine: &Path, udid: &str, limit: &str) -> Server {
    let row = json!({"deviceName": "idle", "kind": "simulator", "udid": SIM,
        "runtime": "", "deviceType": ""});
    smix_simctl::registry::SimRegistry::register(
        &machine.join("devices"),
        "idle",
        serde_json::from_value(row).expect("a registry row"),
    )
    .expect("register in the test's machine directory");
    let stderr = std::fs::File::create(machine.join("stderr")).expect("capture stderr");
    let mut server = Server::from_command(
        Server::command()
            .env("ANDROID_ADB_SERVER_PORT", "1")
            .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
            .env_remove("ANDROID_SDK_ROOT")
            .env("HOME", machine)
            .env("SMIX_MACHINE_DIR", machine)
            .env("SMIX_RUNNER_PORT", a_closed_port().to_string())
            .env("SMIX_UDID", udid)
            .env("SMIX_MCP_IDLE_RELEASE", limit)
            .stderr(stderr),
    );
    server.initialize();
    server
}

fn said(machine: &Path) -> String {
    std::fs::read_to_string(machine.join("stderr")).expect("the server's stderr")
}

fn once_said(machine: &Path, what: &str) -> String {
    let began = Instant::now();
    loop {
        let all = said(machine);
        if all.contains(what) {
            return all;
        }
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "never said {what:?}: {all}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn an_idle_device_whose_runner_did_not_stop_stays_bound_and_is_left_for_a_while() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let mut server = idling(machine.path(), "emulator-6600", "8s");
    let failed = "idle release of emulator-6600: ";
    let all = once_said(machine.path(), failed);
    assert!(all.contains("runner down: "), "{all}");
    let (state, _) = tool(&mut server, 2, "smix_session_state", json!({}));
    assert!(state.to_string().contains("emulator-6600"), "{state}");
    // two more looks at the device, 2 s apart, come before the next try
    std::thread::sleep(Duration::from_millis(4500));
    let all = said(machine.path());
    assert_eq!(all.matches(failed).count(), 1, "{all}");
    assert!(!all.contains("was given back"), "{all}");
}

#[test]
fn an_idle_device_whose_runner_is_gone_says_why_it_is_not_bound() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let mut server = idling(machine.path(), SIM, "1s");
    once_said(machine.path(), "was given back");
    let (reply, _) = tool(&mut server, 2, "smix_tree", json!({}));
    let why = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        why.starts_with(&format!("{SIM} was given back after")),
        "{reply}"
    );
}
