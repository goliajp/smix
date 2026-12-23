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
        let launcher = StandIn::called("xcodebuild-capsule", &host.machine);
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .expect("a port")
            .port();
        let row = Resource::Runner {
            port,
            proc: launcher.proc.clone(),
            bundle: None,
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

/// A capsule recorded with `runner` as its runner, by an up that did or did
/// not turn the simulator on.
fn capsule(host: &Host, port: u16, runner: &ProcIdentity, booted: bool) {
    let mut record = a_capsule_s_record(port);
    record["runner"] = serde_json::to_value(runner).expect("JSON");
    record["booted"] = booted.into();
    let file = capsule_file(host);
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("the records' directory");
    std::fs::write(&file, record.to_string()).expect("write the record");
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
    capsule(&host, runner.port, &one, true);
    names_the_runner(&run(&host, &DOWN, runner.port), &runner);
    assert!(runner.launcher.runs());
    assert_eq!(acts(&host), [""; 0]);
    assert!(capsule_file(&host).exists(), "its record is kept");
}

/// The ledger says smix turned the simulator on; whether the capsule did
/// decides, not that.
#[test]
fn a_simulator_that_was_on_before_the_capsule_stays_on() {
    let mut read = 0;
    for booted in [false, true] {
        let host = host(&format!("capsule-down-booted-{booted}"));
        let runner = Runner::recorded(&host);
        let leases = LeaseDir::at(host.machine.join("leases"));
        add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true })
            .expect("a boot of smix's");
        capsule(&host, runner.port, &runner.launcher.proc, booted);
        let said = text(&run(&host, &DOWN, runner.port));
        assert!(runner.launcher.ends(), "its own runner is ended: {said}");
        let off = acts(&host).iter().any(|l| l.starts_with("simctl shutdown"));
        assert_eq!(off, booted, "{said}");
        assert!(!capsule_file(&host).exists(), "{said}");
        read += 1;
    }
    assert_eq!(read, 2);
}

#[test]
fn a_capsule_is_taken_down_from_a_directory_with_no_workspace() {
    let host = host("capsule-down-anywhere");
    let runner = Runner::recorded(&host);
    capsule(&host, runner.port, &runner.launcher.proc, false);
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
