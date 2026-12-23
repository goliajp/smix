//! `runner up` and `capsule up` on a simulator where they have something
//! to bring up: a registered simulator that is off, and an `xcodebuild`
//! that starts.
//!
//! `xcrun`, `xcodebuild` and `pgrep` are stand-ins first on `PATH`: the
//! simulator boots when `simctl bootstatus` is asked, `xcodebuild` waits
//! until the test ends, and `pgrep` finds no Simulator window. The port is
//! this test's and answers as a runner of this version once `xcodebuild`
//! has started. The ledger and the registry are in a machine directory of
//! the test's own, and the one process each command starts is stopped by
//! the pid it wrote down.
#![cfg(unix)]

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_runner_failure_says_whose_it_is::registered;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::every_command_answers_in_json::executable;
use super::runner_cycle_restarts_a_runner_that_cannot_soft_cycle::{
    a_runner_once_xcodebuild_starts, an_xcodebuild_that_waits, stop_the_xcodebuilds,
};
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use smix_simctl::registry::DeviceKind;
use std::os::unix::process::CommandExt;
use std::process::Output;

const APP: &str = "dev.fixture";

struct Brought {
    host: Host,
    out: Output,
    port: u16,
    /// The pids of the stand-in `xcodebuild`s the command started.
    started: Vec<u32>,
}

/// `smix <line> --runner-port <port> --json` beside a registered
/// simulator that is off.
fn bring_up(tag: &str, line: &[&str]) -> Brought {
    let host = Host::new(tag);
    host.xcrun(&simulator(&host));
    executable(&host.dir.path().join("bin/pgrep"), "#!/bin/sh\nexit 1\n");
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("the temp dir is writable");
    registered(&host, "sim-a", SIMULATOR, DeviceKind::Simulator, None);
    let project = host.dir.path().join("SmixRunner.xcodeproj");
    std::fs::create_dir_all(&project).expect("a project to name");
    let (started, stop) = an_xcodebuild_that_waits(&host);
    let (port, _) = a_runner_once_xcodebuild_starts(started);
    let port_text = port.to_string();
    let mut line = line.to_vec();
    line.extend(["--runner-port", &port_text, "--json"]);
    let out = host
        .command(&line)
        .env("SMIX_RUNNER_PROJECT", &project)
        .env("SMIX_RUNNER_UP_TIMEOUT_SECS", "30")
        .output()
        .expect("smix runs");
    let started = stop_the_xcodebuilds(&host, &stop);
    Brought {
        host,
        out,
        port,
        started,
    }
}

/// What the ledger says of the simulator: its runner rows (port, pid,
/// app) and whether it records that smix booted it.
fn ledger(host: &Host) -> (Vec<(u16, u32, Option<String>)>, bool) {
    let leases = LeaseDir::at(host.machine.join("leases"));
    let ledger = smix_lease::store::read(&leases, SIMULATOR)
        .expect("the ledger reads")
        .expect("a ledger for the simulator");
    let rows: Vec<&Resource> = ledger.known_resources().collect();
    let runners = rows
        .iter()
        .filter_map(|r| {
            if let Resource::Runner {
                port, proc, bundle, ..
            } = r
            {
                Some((*port, proc.pid, bundle.clone()))
            } else {
                None
            }
        })
        .collect();
    let booted = rows
        .iter()
        .any(|r| matches!(r, Resource::Booted { by_us: true }));
    (runners, booted)
}

/// The simulator was booted, one `xcodebuild` was started for it, and
/// the ledger names that process as the runner on the port.
fn booted_and_started(b: &Brought) {
    let said = text(&b.out);
    assert_eq!(b.out.status.code(), Some(0), "{said}");
    let simctl = b.host.asked_xcrun();
    assert!(
        simctl
            .iter()
            .any(|l| l.starts_with(&format!("simctl bootstatus {SIMULATOR} -b"))),
        "the simulator was not booted: {simctl:?}"
    );
    assert_eq!(
        b.started.len(),
        1,
        "one bring-up starts one xcodebuild:\n{said}"
    );
    let argv =
        std::fs::read_to_string(b.host.dir.path().join("bin/xcodebuild.trace")).unwrap_or_default();
    assert!(argv.contains(&format!("id={SIMULATOR}")), "{argv}");
    let (runners, booted) = ledger(&b.host);
    assert_eq!(
        runners,
        [(b.port, b.started[0], Some(APP.to_string()))],
        "{said}"
    );
    assert!(booted, "the ledger does not say smix booted it:\n{said}");
}

#[test]
fn runner_up_boots_the_simulator_and_starts_its_runner() {
    let line = ["runner", "up", "--device", "sim-a", "--app", APP];
    let b = bring_up("ios-up-started", &line);
    booted_and_started(&b);
    let result = object(&b.out, "smix runner up --json");
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["verb"], "runner up", "{result}");
    assert_eq!(
        result["device"],
        serde_json::json!({ "id": SIMULATOR, "kind": "simulator" }),
        "{result}"
    );
}

#[test]
fn capsule_up_boots_the_simulator_starts_its_runner_and_records_the_capsule() {
    let line = [
        "capsule",
        "up",
        "--device",
        "sim-a",
        "--app",
        APP,
        "--no-capture",
    ];
    // one whose process is not found is not guessed at
    let b = bring_up("capsule-up-no-process", &line);
    booted_and_started(&b);
    let said = text(&b.out);
    assert!(
        said.contains(&format!("the process of {SIMULATOR} was not found")),
        "{said}"
    );
    let file = super::a_runner_or_a_capsule_changed_is_read_back::capsule_file(&b.host);
    let capsule = std::fs::read_to_string(&file).expect("a capsule recorded for the simulator");
    assert!(capsule.contains("\"booted\": null"), "{capsule}");

    // the process a simulator that is on runs under, as the table shows it
    let mut simulator = std::process::Command::new("/bin/sh")
        .arg0("launchd_sim")
        .args(["-c", "while :; do sleep 0.1; done"])
        .arg(format!("/made-up/Devices/{SIMULATOR}/data/bootstrap.plist"))
        .spawn()
        .expect("a stand-in simulator");
    let b = bring_up("capsule-up-started", &line);
    simulator.kill().expect("end it");
    simulator.wait().expect("it ends");
    booted_and_started(&b);
    let result = object(&b.out, "smix capsule up --json");
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["verb"], "capsule up", "{result}");
    let file = super::a_runner_or_a_capsule_changed_is_read_back::capsule_file(&b.host);
    let capsule = std::fs::read_to_string(&file).expect("a capsule recorded for the simulator");
    let capsule: serde_json::Value = serde_json::from_str(&capsule).expect("a JSON record");
    // nothing about the capsule goes into the checkout's store
    let store = smix_store::Store::open(&b.host.dir.path().join(".smix")).expect("the store");
    assert_eq!(
        store.capsules().get(SIMULATOR).expect("the store reads"),
        None
    );
    assert_eq!(capsule["runner_port"], b.port, "{capsule}");
    assert_eq!(capsule["no_capture"], true, "{capsule}");
    // the process it started and the boot it made, which `down` goes by
    assert_eq!(capsule["runner"]["pid"], b.started[0], "{capsule}");
    assert_eq!(capsule["booted"]["pid"], simulator.id(), "{capsule}");
}
