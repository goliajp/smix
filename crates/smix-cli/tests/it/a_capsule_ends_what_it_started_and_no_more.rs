//! `capsule up` and `capsule down` beside a runner of somebody else's: the
//! capsule's record names the runner and says whether it turned the
//! simulator on, and nothing else on the device is ended.
#![cfg(unix)]

use super::a_device_change_is_read_back::Host;
use super::a_runner_or_a_capsule_changed_is_read_back::{
    a_capsule_s_record, an_old_record, capsule_file,
};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::runner_cycle_restarts_a_runner_that_cannot_soft_cycle::{
    a_runner_once_xcodebuild_starts, an_xcodebuild_that_waits, stop_the_xcodebuilds,
};
use super::runner_down_two_live_rows::StandIn;
use smix_lease::store::{LeaseDir, add_resource, set_holder};
use smix_lease::{ProcIdentity, Resource};
use std::process::Output;

/// A stand-in `xcodebuild` recorded as the simulator's runner, on a port
/// nobody listens on.
struct Runner {
    launcher: StandIn,
    port: u16,
}

impl Runner {
    fn recorded(host: &Host) -> Self {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .expect("a port")
            .port();
        Self::recorded_on(host, port)
    }

    fn recorded_on(host: &Host, port: u16) -> Self {
        let launcher = StandIn::called("xcodebuild-capsule", &host.machine);
        let row = Resource::Runner {
            port,
            proc: launcher.proc.clone(),
            bundle: Some("a.b".into()),
            log: Some("/made-up/tree/.smix/runner/a.log".into()),
        };
        let leases = LeaseDir::at(host.machine.join("leases"));
        add_resource(&leases, SIMULATOR, row).expect("record it");
        // the command that brought it up has exited
        set_holder(&leases, SIMULATOR, before(&launcher.proc)).expect("its holder");
        Runner { launcher, port }
    }
}

/// A process that had the pid of `now` before it, and has ended.
fn before(now: &ProcIdentity) -> ProcIdentity {
    ProcIdentity {
        started_at: "Thu Jan  1 00:00:00 1970".into(),
        ..now.clone()
    }
}

fn host(tag: &str) -> Host {
    let host = Host::new(tag);
    host.xcrun(&format!(
        "simctl\\ shutdown*) exit 0;;\n{}",
        simulator(&host)
    ));
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a checkout");
    host
}

/// A capsule recorded with `runner` as its runner, by an up that turned the
/// simulator on when the ledger of `booted` began, if it did.
fn capsule(host: &Host, port: u16, runner: &ProcIdentity, booted: Option<String>) {
    let mut record = a_capsule_s_record(port);
    record["runner"] = serde_json::to_value(runner).expect("JSON");
    record["booted"] = booted.into();
    let file = capsule_file(host);
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("the records' directory");
    std::fs::write(&file, record.to_string()).expect("write the record");
}

/// Since when the simulator's ledger runs.
fn since(host: &Host) -> String {
    let leases = LeaseDir::at(host.machine.join("leases"));
    let lease = smix_lease::store::read(&leases, SIMULATOR).expect("read");
    lease.expect("a ledger").acquired_at
}

fn run(host: &Host, line: &[&str], port: u16) -> Output {
    let mut command = host.command(line);
    command.env("SMIX_RUNNER_PORT", port.to_string());
    command.output().expect("smix runs")
}

const UP: [&str; 7] = [
    "capsule",
    "up",
    "--device",
    SIMULATOR,
    "--app",
    "a.b",
    "--no-capture",
];
const DOWN: [&str; 4] = ["capsule", "down", "--device", SIMULATOR];

/// What was asked of simctl besides its list.
fn acts(host: &Host) -> Vec<String> {
    let mut asked = host.asked_xcrun();
    asked.retain(|l| !l.starts_with("simctl list"));
    asked
}

/// Refused with whose runner it is before what its owner can do.
fn names_the_runner(out: &Output, runner: &Runner) {
    let said = text(out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let whose = format!(
        "the runner on port {} (pid {},",
        runner.port, runner.launcher.proc.pid
    );
    let at = said
        .find(&whose)
        .unwrap_or_else(|| panic!("{whose:?}: {said}"));
    let checkout = said.find("in the checkout /made-up/tree").expect("whose");
    let way = said.find("smix runner down").expect("a way on");
    assert!(at < checkout && checkout < way, "{said}");
    assert!(said.contains("for whoever owns it"), "{said}");
}

#[test]
fn a_runner_no_capsule_of_this_smix_has_is_not_taken_into_one() {
    let host = host("capsule-up-beside-a-runner");
    let runner = Runner::recorded(&host);
    names_the_runner(&run(&host, &UP, runner.port), &runner);
    assert!(runner.launcher.runs());
    assert_eq!(acts(&host), [""; 0]);
    assert!(!capsule_file(&host).exists());
}

#[test]
fn a_capsule_that_is_over_does_not_end_the_runner_that_came_after_it() {
    let host = host("capsule-down-beside-a-runner");
    let runner = Runner::recorded(&host);
    let one = before(&runner.launcher.proc);
    capsule(&host, runner.port, &one, Some(since(&host)));
    names_the_runner(&run(&host, &DOWN, runner.port), &runner);
    assert!(runner.launcher.runs());
    assert_eq!(acts(&host), [""; 0]);
    assert!(capsule_file(&host).exists(), "its record is kept");
}

/// The ledger says smix turned the simulator on; whether the capsule did, and
/// whether that boot is still the one that is on, decides.
#[test]
fn only_the_boot_a_capsule_made_is_ended_with_it() {
    let mut read = 0;
    for (tag, booted, off) in [
        ("on-before", None, false),
        ("on-again", Some("2026-01-01T00:00:00Z"), false),
        ("its-own", Some(""), true),
    ] {
        let host = host(&format!("capsule-down-{tag}"));
        let runner = Runner::recorded(&host);
        let leases = LeaseDir::at(host.machine.join("leases"));
        add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true })
            .expect("a boot of smix's");
        let booted = booted.map(|at| {
            if at.is_empty() {
                since(&host)
            } else {
                at.into()
            }
        });
        capsule(&host, runner.port, &runner.launcher.proc, booted);
        let said = text(&run(&host, &DOWN, runner.port));
        assert!(runner.launcher.ends(), "its own runner is ended: {said}");
        let was_off = acts(&host).iter().any(|l| l.starts_with("simctl shutdown"));
        assert_eq!(was_off, off, "{tag}: {said}");
        assert!(!capsule_file(&host).exists(), "{said}");
        read += 1;
    }
    assert_eq!(read, 3);
}

/// A cycle starts another process: it is the capsule's as the one before was.
#[test]
fn a_capsule_whose_runner_was_cycled_is_taken_down_with_it() {
    let host = host("capsule-down-cycled");
    std::fs::write(host.at("on"), "").expect("the simulator is on");
    let project = host.dir.path().join("SmixRunner.xcodeproj");
    std::fs::create_dir_all(&project).expect("a project to name");
    let (started, stop) = an_xcodebuild_that_waits(&host);
    let (port, _) = a_runner_once_xcodebuild_starts(started.clone());
    let runner = Runner::recorded_on(&host, port);
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true }).expect("a boot of smix's");
    capsule(&host, port, &runner.launcher.proc, None);
    let port_text = port.to_string();
    let cycled = host
        .command(&["runner", "cycle", "--runner-port", &port_text])
        .env("SMIX_RUNNER_PROJECT", &project)
        .env("SMIX_RUNNER_UP_TIMEOUT_SECS", "30")
        .output()
        .expect("smix runs");
    let record = std::fs::read_to_string(capsule_file(&host)).expect("its record");
    // the port answers for as long as the mark is there
    std::fs::remove_file(&started).expect("an xcodebuild was started");
    let down = run(&host, &DOWN, port);
    let pids = stop_the_xcodebuilds(&host, &stop);
    assert_eq!(cycled.status.code(), Some(0), "{}", text(&cycled));
    assert!(runner.launcher.ends(), "{}", text(&cycled));
    let record: serde_json::Value = serde_json::from_str(&record).expect("JSON");
    assert_eq!(pids.len(), 1, "{}", text(&cycled));
    assert_eq!(record["runner"]["pid"], pids[0], "{record}");
    assert_eq!(down.status.code(), Some(0), "{}", text(&down));
    assert!(!capsule_file(&host).exists(), "{}", text(&down));
}

/// `capsule up` on the capsule that is up changes neither its runner nor
/// which boot is its own.
#[test]
fn a_capsule_that_is_up_goes_on_being_the_same_one() {
    let host = host("capsule-up-again");
    std::fs::write(host.at("on"), "").expect("the simulator is on");
    let up = host.dir.path().join("answers");
    std::fs::write(&up, "").expect("its runner answers");
    let (port, _) = a_runner_once_xcodebuild_starts(up);
    let runner = Runner::recorded_on(&host, port);
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true }).expect("a boot of smix's");
    let began = since(&host);
    capsule(&host, port, &runner.launcher.proc, Some(began.clone()));
    let out = run(&host, &UP, port);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(runner.launcher.runs(), "{}", text(&out));
    let record = std::fs::read_to_string(capsule_file(&host)).expect("its record");
    let record: serde_json::Value = serde_json::from_str(&record).expect("JSON");
    assert_eq!(
        record["runner"]["pid"], runner.launcher.proc.pid,
        "{record}"
    );
    assert_eq!(record["booted"], began, "{record}");
}

/// The runner comes up while `capsule up` waits for the simulator: it is no
/// more this capsule's than one that was there before.
#[test]
fn a_runner_that_came_up_during_the_boot_is_not_taken_into_the_capsule() {
    let host = host("capsule-up-overtaken");
    let runner = Runner::recorded(&host);
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true }).expect("a boot of smix's");
    let file = host.machine.join(format!("leases/{SIMULATOR}.json"));
    let later = host.machine.join("later.json");
    std::fs::rename(&file, &later).expect("keep its ledger back");
    host.xcrun(&format!(
        "simctl\\ bootstatus*) mv '{}' '{}'; touch '{}'; exit 0;;\n{}",
        later.display(),
        file.display(),
        host.at("on"),
        simulator(&host)
    ));
    // on for whoever brought that runner up
    std::fs::write(host.at("on"), "").expect("the simulator is on");
    names_the_runner(&run(&host, &UP, runner.port), &runner);
    assert!(runner.launcher.runs());
    assert!(!capsule_file(&host).exists());
}

#[test]
fn a_capsule_is_taken_down_from_a_directory_with_no_workspace() {
    let host = host("capsule-down-anywhere");
    let runner = Runner::recorded(&host);
    capsule(&host, runner.port, &runner.launcher.proc, None);
    std::fs::remove_dir(host.dir.path().join(".smix")).expect("no workspace");
    let out = run(&host, &DOWN, runner.port);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(runner.launcher.ends(), "{}", text(&out));
    assert!(!capsule_file(&host).exists());
}

/// The file from before the store: an older smix with nothing in its store
/// goes by it.
#[test]
fn a_capsule_does_not_come_up_beside_the_file_an_older_smix_goes_by() {
    let host = host("capsule-up-beside-a-file");
    let file = an_old_record(&host, 22_997);
    let out = run(&host, &UP, 22_997);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("an older smix recorded a capsule"), "{said}");
    assert!(said.contains(&file.display().to_string()), "{said}");
    assert_eq!(acts(&host), [""; 0]);
    assert!(file.exists());
}
