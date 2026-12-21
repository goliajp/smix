//! The rows of `runner down`, and of the commands that find a runner's
//! port and platform before they dial it.

use std::process::Output;

use super::a_device_change_is_read_back::Host;
use super::a_runner_failure_says_whose_it_is::{
    Row, SIMULATOR, a_forward_recorded, a_runner_recorded, driven, host, leases, registered, run,
    smix_on, with_a_simulator,
};
use smix_simctl::registry::DeviceKind;

fn down(host: &Host, more: &[&str]) -> Output {
    let line = ["runner", "down", "--device", "sim-a", "--json"];
    run(host, &[&line[..], more].concat())
}

/// `runner down` with no device and no port of any kind, an exported one
/// included.
fn down_naming_no_runner() -> Output {
    smix_on(&host("down-unnamed"), &["runner", "down", "--json"])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs")
}

fn down_on_android_with_no_device() -> Output {
    run(
        &host("down-android"),
        &["runner", "down", "--platform", "android", "--json"],
    )
}

fn down_with_no_record() -> Output {
    down(&with_a_simulator("down-none"), &[])
}

fn down_naming_a_forward_and_another_port() -> Output {
    let host = with_a_simulator("down-forward");
    a_forward_recorded(&host, 22984);
    down(&host, &["--runner-port", "22985"])
}

fn down_naming_two_runners() -> Output {
    let host = with_a_simulator("down-two");
    a_runner_recorded(&host, 22986);
    down(&host, &["--runner-port", "22987"])
}

/// A ledger for the simulator that is no ledger.
fn with_a_ledger_that_does_not_read(tag: &str) -> Host {
    let host = with_a_simulator(tag);
    let ledger = leases(&host).path().join(format!("{SIMULATOR}.json"));
    std::fs::create_dir_all(ledger.parent().expect("a directory")).expect("the ledgers' place");
    std::fs::write(ledger, "{ not a ledger").expect("write");
    host
}

fn down_with_a_ledger_that_does_not_read() -> Output {
    down(&with_a_ledger_that_does_not_read("down-unread"), &[])
}

fn tree_of_a_device_nothing_knows() -> Output {
    let line = ["tree", "--device", "made-up-name", "--json"];
    run(&host("dial-unknown"), &line)
}

/// An exported port comes before the ledger, so none is exported here.
fn tree_with_a_ledger_that_does_not_read() -> Output {
    let host = with_a_ledger_that_does_not_read("dial-unread");
    smix_on(&host, &["tree", "--device", "sim-a", "--json"])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs")
}

fn tree_of_an_emulator_that_is_not_running() -> Output {
    let host = host("dial-emulator-away");
    let avd = Some("made-up-avd-c12");
    registered(&host, "pixel", "emulator-5996", DeviceKind::Emulator, avd);
    // with no port exported the ladder asks adb where the alias runs
    // before it reads the registry
    smix_on(&host, &["tree", "--device", "pixel", "--json"])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs")
}

const ROWS: [Row; 9] = [
    Row {
        origin: "runner_down.rs:unnamed_down_port",
        fails: "the caller names no runner to stop",
        cause: "flow",
        says: "runner down stops one runner: name it with --device",
        drive: down_naming_no_runner,
    },
    Row {
        origin: "runner_down.rs:run (android, no device)",
        fails: "the caller asks for the Android runner and names no device",
        cause: "flow",
        says: "runner down --platform android needs --device <adb-serial>",
        drive: down_on_android_with_no_device,
    },
    Row {
        origin: "runner_down.rs:ios_down_port (no record)",
        fails: "the caller names a device no runner is recorded for",
        cause: "flow",
        says: "so nothing was stopped. `smix status` shows",
        drive: down_with_no_record,
    },
    Row {
        origin: "runner_down.rs:ios_down_port (a forward and another port)",
        fails: "the caller's device has a forward on one port and the port typed is another",
        cause: "flow",
        says: "only a port forward on port 22984, not 22985",
        drive: down_naming_a_forward_and_another_port,
    },
    Row {
        origin: "runner_down.rs:two_runners_named (down)",
        fails: "the caller's device and port name two runners",
        cause: "flow",
        says: "is on port 22986, not 22987 — nothing was stopped",
        drive: down_naming_two_runners,
    },
    Row {
        origin: "smix-capsule runner_state.rs:find (read the ledger)",
        fails: "the device's ledger on this machine does not read",
        cause: "host",
        says: "read the ledger for 00000000-0000-4000-8000-0000000C12A0",
        drive: down_with_a_ledger_that_does_not_read,
    },
    Row {
        origin: "smix-target port.rs:platform (NoPlatform::Device)",
        fails: "the caller names a device nothing registered and no tool lists",
        cause: "flow",
        says: "made-up-name",
        drive: tree_of_a_device_nothing_knows,
    },
    Row {
        origin: "smix-target port.rs:recorded_runner_port (PortUnreadable)",
        fails: "the device's ledger does not read, so its runner's port is not known",
        cause: "host",
        says: "could not be read from its ledger",
        drive: tree_with_a_ledger_that_does_not_read,
    },
    Row {
        origin: "smix-target address.rs:address (Emulator)",
        fails: "the alias names an emulator whose AVD is not running",
        cause: "device",
        says: "pixel names an emulator that cannot be reached now",
        drive: tree_of_an_emulator_that_is_not_running,
    },
];

#[test]
fn a_failed_runner_down_or_a_runner_that_cannot_be_dialled_says_whose_failure_it_is() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 9);
}
