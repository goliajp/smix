//! A device with no command for a while is given back. The session says so
//! only once the runner has stopped; while it has not, the device stays bound
//! and the stop is not tried again at every look. A device the session does
//! not hold is only unbound.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::an_android_device_of_another_session_is_not_taken::{
    OURS, adb, brought_up, machine, serve_idling,
};
use super::bound_runner::a_closed_port;
use super::server::Server;
use serde_json::json;
use smix_lease::store::LeaseDir;
use std::path::Path;
use std::time::{Duration, Instant};

fn read(machine: &Path, name: &str) -> String {
    std::fs::read_to_string(machine.join(name)).unwrap_or_default()
}

/// The file `name`, once it holds `what`.
fn once(machine: &Path, name: &str, what: &str) -> String {
    let began = Instant::now();
    loop {
        let all = read(machine, name);
        if all.contains(what) {
            return all;
        }
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "never in {name}: {what:?}: {all}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn an_idle_device_whose_runner_stopped_is_given_back() {
    let (port, _runner, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    adb(machine.path(), &format!("{OURS} tcp:{port} tcp:28080\n"));
    let _host_side = brought_up(machine.path(), &leases, port);
    let mut server = serve_idling(machine.path(), Some(OURS), port, "2s");
    // the first tool takes the device, whatever it then reads
    tool(&mut server, 2, "smix_tree", json!({}));
    once(machine.path(), "stderr", "was given back");
    assert!(read(machine.path(), "asked").contains("force-stop"));
    let (reply, _) = tool(&mut server, 3, "smix_tree", json!({}));
    let why = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        why.starts_with(&format!("{OURS} was given back after")),
        "{reply}"
    );
}

#[test]
fn an_idle_device_whose_runner_did_not_stop_stays_bound_and_is_left_for_a_while() {
    let (port, _runner, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    adb(machine.path(), "");
    // an adb that fails whatever it is asked
    let sdk = machine.path().join("sdk/platform-tools/adb");
    std::fs::copy(
        super::no_adb_sdk::no_adb_sdk().join("platform-tools/adb"),
        sdk,
    )
    .expect("the failing adb");
    let _host_side = brought_up(machine.path(), &leases, port);
    let mut server = serve_idling(machine.path(), Some(OURS), port, "8s");
    tool(&mut server, 2, "smix_tree", json!({}));
    let failed = format!("idle release of {OURS}: ");
    let all = once(machine.path(), "stderr", &failed);
    assert!(all.contains("runner down: "), "{all}");
    let (state, _) = tool(&mut server, 3, "smix_session_state", json!({}));
    assert!(state.to_string().contains(OURS), "{state}");
    // two more looks at the device, 2 s apart, come before the next try
    std::thread::sleep(Duration::from_millis(4500));
    let all = read(machine.path(), "stderr");
    assert_eq!(all.matches(&failed).count(), 1, "{all}");
    assert!(!all.contains("was given back"), "{all}");
}

/// A runner somebody brought up from a terminal, and a server that was given
/// the device at startup and has not driven it since.
#[test]
fn an_idle_device_no_tool_drove_is_only_unbound() {
    let (port, _runner, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    let forwards = format!("{OURS} tcp:{port} tcp:28080\n");
    adb(machine.path(), &forwards);
    let _host_side = brought_up(machine.path(), &leases, port);
    let before = smix_lease::store::read(&leases, OURS).expect("reads");
    let mut server = serve_idling(machine.path(), Some(OURS), port, "1s");
    once(machine.path(), "stderr", "with no command");
    let (reply, _) = tool(&mut server, 2, "smix_tree", json!({}));
    let why = reply["error"]["message"].as_str().unwrap_or_default();
    assert_eq!(read(machine.path(), "asked"), "", "{why}");
    assert!(
        why.starts_with(&format!("{OURS} was unbound after")) && why.contains("left as they are"),
        "{reply}"
    );
    assert_eq!(read(machine.path(), "forwards"), forwards);
    assert_eq!(
        smix_lease::store::read(&leases, OURS).expect("reads"),
        before
    );
}

/// The session drove the device, and another one has it since.
#[test]
fn an_idle_device_another_session_took_over_is_only_unbound() {
    let (port, _runner, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    adb(machine.path(), "");
    let _host_side = brought_up(machine.path(), &leases, port);
    let mut server = serve_idling(machine.path(), Some(OURS), port, "3s");
    tool(&mut server, 2, "smix_tree", json!({}));
    let lease = || smix_lease::store::read(&leases, OURS).expect("reads");
    assert_eq!(lease().map(|l| l.holder.pid), Some(server.pid()));
    let session = StandIn::called("took-it-over", machine.path());
    smix_lease::store::set_holder(&leases, OURS, session.proc.clone()).expect("the holder");
    let before = lease();
    let said = once(machine.path(), "stderr", "with no command");
    assert!(said.contains("was unbound after"), "{said}");
    assert!(!read(machine.path(), "asked").contains("force-stop"));
    assert_eq!(lease(), before);
}

/// The device lists itself slowly, so the bring-up outlasts the idle limit.
#[test]
fn a_bring_up_is_not_ended_by_an_idle_release_and_the_session_still_answers() {
    let (port, _runner, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    adb(machine.path(), &format!("{OURS} tcp:{port} tcp:28080\n"));
    std::fs::write(machine.path().join("slow"), "").expect("a slow list");
    let _host_side = brought_up(machine.path(), &leases, port);
    let mut server = serve_idling(machine.path(), Some(OURS), port, "2s");
    tool(&mut server, 2, "smix_tree", json!({}));
    server.notify(json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": { "name": "smix_use",
            "arguments": {"udid": OURS, "bundleId": "com.example.app"} }
    }));
    once(machine.path(), "asked", "devices");
    // its answer comes before the one of smix_use
    let (state, _) = tool(&mut server, 4, "smix_session_state", json!({}));
    assert!(state.to_string().contains(OURS), "{state}");
    assert!(!read(machine.path(), "asked").contains("listed"));
    let asked = once(machine.path(), "asked", "listed");
    let during = asked.split("listed").next().expect("before the list");
    assert!(
        !during.contains("force-stop"),
        "ended while it came up: {asked}"
    );
}

const SIM: &str = "00000000-0000-4000-8000-0000000006C1";

/// A server that `SMIX_UDID` bound to a simulator, whose runner somebody
/// brought up before. No tool takes the lease of such a device.
fn on_a_simulator(machine: &Path, limit: &str) -> (Server, StandIn, LeaseDir) {
    let row = json!({"deviceName": "idle", "kind": "simulator", "udid": SIM,
        "runtime": "", "deviceType": ""});
    smix_simctl::registry::SimRegistry::register(
        &machine.join("devices"),
        "idle",
        serde_json::from_value(row).expect("a registry row"),
    )
    .expect("register in the test's machine directory");
    let port = a_closed_port();
    let runner = StandIn::called("xcodebuild", machine);
    let leases = LeaseDir::at(machine.join("leases"));
    let row = smix_lease::Resource::Runner {
        port,
        proc: runner.proc.clone(),
        bundle: None,
        log: None,
    };
    smix_lease::store::add_resource(&leases, SIM, row).expect("record the runner");
    let server = serve_idling(machine, Some(SIM), port, limit);
    (server, runner, leases)
}

#[test]
fn an_idle_simulator_the_tools_drove_is_given_back() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let (mut server, runner, leases) = on_a_simulator(machine.path(), "2s");
    tool(&mut server, 2, "smix_tree", json!({}));
    let said = once(machine.path(), "stderr", "with no command");
    assert!(
        said.contains(&format!("{SIM} was given back after")),
        "{said}"
    );
    assert!(!runner.runs(), "its runner still runs");
    let left = smix_lease::store::read(&leases, SIM).expect("reads");
    assert_eq!(left, None);
}

#[test]
fn an_idle_simulator_no_tool_drove_is_only_unbound() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let (mut server, runner, leases) = on_a_simulator(machine.path(), "1s");
    let before = smix_lease::store::read(&leases, SIM).expect("reads");
    once(machine.path(), "stderr", "with no command");
    let (reply, _) = tool(&mut server, 2, "smix_tree", json!({}));
    let why = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        why.starts_with(&format!("{SIM} was unbound after")),
        "{reply}"
    );
    assert!(runner.runs());
    assert_eq!(
        smix_lease::store::read(&leases, SIM).expect("reads"),
        before
    );
}
