//! A runner command that fails with a sentence says whose failure it is.
//!
//! Each of these printed `cause: "unknown"` with `--json`: the sentence was
//! built where the code knew what had failed, and nothing carried that to
//! the result. A row is one place a sentence is built; every row is driven
//! through the real binary on a machine directory of its own.

use std::process::Output;

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use smix_simctl::registry::DeviceKind;

pub(super) const SIMULATOR: &str = "00000000-0000-4000-8000-0000000C12A0";
pub(super) const PHONE: &str = "00000000-0000000000000C1A";
const NO_EMULATORS: &str = "devices*) echo 'List of devices attached'; exit 0;;";

pub(super) struct Row {
    /// The function the sentence is built in.
    pub(super) origin: &'static str,
    pub(super) fails: &'static str,
    pub(super) cause: &'static str,
    /// Words of the sentence, which the result's `message` holds whole.
    pub(super) says: &'static str,
    pub(super) drive: fn() -> Output,
}

/// A machine with an `adb` that lists no device, and `line` run on it
/// with nothing of the caller's shell about a runner.
pub(super) fn smix_on(host: &Host, line: &[&str]) -> std::process::Command {
    let mut command = host.command(line);
    command
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_RUNNER_PROJECT")
        .env_remove("SMIX_RUNNER_UP_TIMEOUT_SECS")
        .env_remove("XDG_DATA_HOME");
    command
}

pub(super) fn run(host: &Host, line: &[&str]) -> Output {
    smix_on(host, line).output().expect("smix runs")
}

pub(super) fn host(tag: &str) -> Host {
    in_a_workspace(Host::with_adb(&format!("runner-whose-{tag}"), NO_EMULATORS))
}

/// The runner commands look for a workspace above where they are run.
fn in_a_workspace(host: Host) -> Host {
    // no command here reaches the machine's own simctl
    host.xcrun("simctl\\ list\\ devices*) echo '{\"devices\":{}}';;");
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    host
}

fn register(host: &Host, alias: &str, id: &str, kind: &str, more: &[&str]) {
    let mut line = vec!["sim", "register", alias, "--device", id, "--kind", kind];
    line.extend(more);
    let out = run(host, &line);
    assert_eq!(out.status.code(), Some(0), "{line:?}: {}", text(&out));
}

/// Write a row to the registry: `sim register` asks simctl for a
/// simulator and looks for an emulator's AVD.
pub(super) fn registered(host: &Host, alias: &str, id: &str, kind: DeviceKind, avd: Option<&str>) {
    let row = smix_simctl::registry::RegisteredSim {
        device_name: alias.into(),
        udid: id.into(),
        runtime: String::new(),
        device_type: String::new(),
        avd_name: avd.map(str::to_string),
        locale: None,
        runner_port: None,
        kind,
        destructive_opt_in: Default::default(),
    };
    smix_simctl::registry::SimRegistry::register(&host.machine.join("devices"), alias, row)
        .expect("register on the machine of the test");
}

/// A machine whose registry holds the simulator as `sim-a`.
pub(super) fn with_a_simulator(tag: &str) -> Host {
    let host = host(tag);
    registered(&host, "sim-a", SIMULATOR, DeviceKind::Simulator, None);
    host
}

/// A process that is not running: a row that names it is a row left behind.
fn nobody() -> ProcIdentity {
    ProcIdentity {
        pid: 999_999,
        started_at: "Thu Sep 24 10:00:00 2026".into(),
        cmd: "xcodebuild test-without-building".into(),
    }
}

pub(super) fn leases(host: &Host) -> LeaseDir {
    LeaseDir::at(host.machine.join("leases"))
}

pub(super) fn a_runner_recorded(host: &Host, port: u16) {
    let runner = Resource::Runner {
        port,
        proc: nobody(),
        bundle: None,
        log: None,
    };
    smix_lease::store::add_resource(&leases(host), SIMULATOR, runner).expect("record the runner");
}

pub(super) fn a_forward_recorded(host: &Host, port: u16) {
    let forward = Resource::PortForward {
        local_port: port,
        device_port: port,
        proc: nobody(),
    };
    smix_lease::store::add_resource(&leases(host), SIMULATOR, forward).expect("record a forward");
}

fn uninstall_on_ios() -> Output {
    let line = ["runner", "uninstall", "--platform", "ios", "--device", "x"];
    run(&host("uninstall-ios"), &[&line[..], &["--json"]].concat())
}

fn cycle_on_android() -> Output {
    run(
        &host("cycle-android"),
        &["runner", "cycle", "--platform", "android", "--json"],
    )
}

fn cycle(host: &Host, more: &[&str]) -> Output {
    let line = ["runner", "cycle", "--device", "sim-a", "--json"];
    run(host, &[&line[..], more].concat())
}

fn cycle_with_no_record() -> Output {
    cycle(&with_a_simulator("cycle-none"), &[])
}

fn cycle_with_a_forward_only() -> Output {
    let host = with_a_simulator("cycle-forward");
    a_forward_recorded(&host, 22981);
    cycle(&host, &[])
}

fn cycle_naming_two_runners() -> Output {
    let host = with_a_simulator("cycle-two");
    a_runner_recorded(&host, 22982);
    cycle(&host, &["--runner-port", "22983"])
}

fn up_with_a_wait_that_is_no_number() -> Output {
    let host = in_a_workspace(Host::with_adb(
        "runner-whose-up-wait",
        "devices*) echo 'List of devices attached'; echo 'emulator-5998\tdevice'; exit 0;;",
    ));
    let line = ["runner", "up", "--platform", "android", "--json"];
    smix_on(&host, &[&line[..], &["--device", "emulator-5998"]].concat())
        .env("SMIX_RUNNER_UP_TIMEOUT_SECS", "soon")
        .output()
        .expect("smix runs")
}

fn a_phone_with_a_prefix(tag: &str) -> Host {
    let host = host(tag);
    let prefix = ["--runner-bundle-prefix", "com.example.team"];
    register(&host, "phone", PHONE, "physical-ios", &prefix);
    host
}

fn up_on_android_for_a_device_registered_with_a_prefix() -> Output {
    let host = a_phone_with_a_prefix("up-registered-prefix");
    let line = ["runner", "up", "--device", "phone", "--json"];
    run(&host, &[&line[..], &["--platform", "android"]].concat())
}

fn up_with_a_kept_prefix_that_does_not_read() -> Output {
    let host = a_phone_with_a_prefix("up-prefix-unread");
    let kept = host.machine.join("runner-bundle-prefix").join(PHONE);
    std::fs::write(kept, "not a prefix").expect("the file is there");
    run(&host, &["runner", "up", "--device", "phone", "--json"])
}

pub(super) const ROWS: [Row; 8] = [
    Row {
        origin: "cmd/runner.rs:runner (uninstall)",
        fails: "the caller asks an iOS device to uninstall a runner package",
        cause: "flow",
        says: "runner uninstall is Android-only",
        drive: uninstall_on_ios,
    },
    Row {
        origin: "cmd/runner.rs:runner (cycle)",
        fails: "the caller asks for a cycle on Android, which has none",
        cause: "flow",
        says: "runner cycle has no Android path",
        drive: cycle_on_android,
    },
    Row {
        origin: "runner_down.rs:ios_cycle_port (no record)",
        fails: "the caller names a device no runner is recorded for",
        cause: "flow",
        says: "so there is none to cycle. `smix runner up",
        drive: cycle_with_no_record,
    },
    Row {
        origin: "runner_down.rs:ios_cycle_port (a forward only)",
        fails: "the caller names a device that has a port forward and no runner",
        cause: "flow",
        says: "only a port forward on port 22981, so there is none to cycle",
        drive: cycle_with_a_forward_only,
    },
    Row {
        origin: "runner_down.rs:two_runners_named (cycle)",
        fails: "the caller's device and port name two runners",
        cause: "flow",
        says: "answers on port 22982, not 22983 — nothing was cycled",
        drive: cycle_naming_two_runners,
    },
    Row {
        origin: "smix-capsule runner.rs:up_timeout_secs",
        fails: "SMIX_RUNNER_UP_TIMEOUT_SECS is set to no number",
        cause: "flow",
        says: "SMIX_RUNNER_UP_TIMEOUT_SECS=\"soon\" is not a whole number of seconds",
        drive: up_with_a_wait_that_is_no_number,
    },
    Row {
        origin: "cmd/runner/signed_as.rs:bundle_prefix_for (registered)",
        fails: "the caller asks for an unsigned runner on a device registered with a prefix",
        cause: "flow",
        says: "is registered with runnerBundlePrefix com.example.team",
        drive: up_on_android_for_a_device_registered_with_a_prefix,
    },
    Row {
        origin: "stored_prefix.rs:stored",
        fails: "the file that keeps the device's prefix does not hold one",
        cause: "host",
        says: "does not hold a bundle id prefix",
        drive: up_with_a_kept_prefix_that_does_not_read,
    },
];

/// Drive every row: exit 1, one object, not ok, the row's cause, and the
/// sentence stderr gave as the message. The number of rows driven.
pub(super) fn driven(rows: &[Row]) -> usize {
    let mut driven = 0;
    let mut wrong = Vec::new();
    for row in rows {
        let out = (row.drive)();
        let what = row.origin;
        assert_eq!(out.status.code(), Some(1), "{what}: {}", text(&out));
        let said = object(&out, what);
        assert_eq!(said["ok"], false, "{what}: {said}");
        let message = said["message"].as_str().expect("a sentence");
        assert!(message.contains(row.says), "{what}: {said}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(&format!("error: {message}")),
            "{what}: the message is not the sentence on stderr: {stderr}"
        );
        if said["cause"] != row.cause {
            wrong.push(format!(
                "{what} ({}) is the {}'s and printed {}",
                row.fails, row.cause, said["cause"]
            ));
        }
        driven += 1;
    }
    assert_eq!(wrong, Vec::<String>::new(), "{}", wrong.join("\n"));
    driven
}

#[test]
fn a_failed_runner_up_cycle_or_uninstall_says_whose_failure_it_is() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 8);
}
