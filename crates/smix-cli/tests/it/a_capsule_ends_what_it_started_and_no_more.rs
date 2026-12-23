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
use super::every_command_answers_in_json::executable;
use super::nobody_listens::{NobodyListens, nobody_listens};
use super::plain_runner::stand_in::serving;
use super::plain_runner::{Answer, runner_that};
use super::runner_cycle_restarts_a_runner_that_cannot_soft_cycle::{
    a_runner_once_xcodebuild_starts, an_xcodebuild_that_waits, stop_the_xcodebuilds,
};
use super::runner_down_two_live_rows::StandIn;
use smix_lease::store::{LeaseDir, add_resource, identify_self, set_holder};
use smix_lease::{ProcIdentity, Resource};
use std::io::{Read, Write};
use std::process::Output;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A stand-in `xcodebuild` recorded as the simulator's runner, on a port
/// nobody listens on.
struct Runner {
    launcher: StandIn,
    port: u16,
    _nobody: Option<NobodyListens>,
}

impl Runner {
    fn recorded(host: &Host) -> Self {
        let nobody = nobody_listens();
        let mut runner = Self::recorded_on(host, nobody.port());
        runner._nobody = Some(nobody);
        runner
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
        Runner {
            launcher,
            port,
            _nobody: None,
        }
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
/// simulator on as the process `booted`, if it did.
fn capsule(host: &Host, port: u16, runner: &ProcIdentity, booted: Option<ProcIdentity>) {
    let mut record = a_capsule_s_record(port);
    record["runner"] = serde_json::to_value(runner).expect("JSON");
    record["booted"] = serde_json::to_value(booted).expect("JSON");
    let file = capsule_file(host);
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("the records' directory");
    std::fs::write(&file, record.to_string()).expect("write the record");
}

/// The capsule's record as it is now.
fn recorded(host: &Host) -> serde_json::Value {
    let text = std::fs::read_to_string(capsule_file(host)).expect("its record");
    serde_json::from_str(&text).expect("JSON")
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
    capsule(&host, runner.port, &one, Some(identify_self()));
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
    for (tag, booted, left) in [
        (
            "on-before",
            None,
            "does not say that `capsule up` turned it on",
        ),
        (
            "on-again",
            Some(before(&identify_self())),
            "the boot `capsule up` made has ended",
        ),
        ("its-own", Some(identify_self()), ""),
    ] {
        let host = host(&format!("capsule-down-{tag}"));
        let runner = Runner::recorded(&host);
        let leases = LeaseDir::at(host.machine.join("leases"));
        add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true })
            .expect("a boot of smix's");
        capsule(&host, runner.port, &runner.launcher.proc, booted);
        let said = text(&run(&host, &DOWN, runner.port));
        assert!(runner.launcher.ends(), "its own runner is ended: {said}");
        let was_off = acts(&host).iter().any(|l| l.starts_with("simctl shutdown"));
        assert_eq!(was_off, left.is_empty(), "{tag}: {said}");
        assert!(said.contains(left), "{tag}: {said}");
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
    // what that process starts later is its own
    assert!(record.get("restarted_by").is_none(), "{record}");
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
    capsule(&host, port, &runner.launcher.proc, Some(identify_self()));
    let out = run(&host, &UP, port);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(runner.launcher.runs(), "{}", text(&out));
    let record = std::fs::read_to_string(capsule_file(&host)).expect("its record");
    let record: serde_json::Value = serde_json::from_str(&record).expect("JSON");
    assert_eq!(
        record["runner"]["pid"], runner.launcher.proc.pid,
        "{record}"
    );
    assert_eq!(record["booted"]["pid"], std::process::id(), "{record}");
}

/// Its runner ended and the simulator stayed on: the one an `up` starts now is
/// of the same capsule, and so is the boot.
#[test]
fn a_capsule_up_again_after_its_runner_ended_keeps_the_boot_it_made() {
    let host = host("capsule-up-runner-gone");
    std::fs::write(host.at("on"), "").expect("the simulator is on");
    let project = host.dir.path().join("SmixRunner.xcodeproj");
    std::fs::create_dir_all(&project).expect("a project to name");
    let (started, stop) = an_xcodebuild_that_waits(&host);
    let (port, _) = a_runner_once_xcodebuild_starts(started);
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true }).expect("a boot of smix's");
    set_holder(&leases, SIMULATOR, before(&identify_self())).expect("its holder");
    capsule(
        &host,
        port,
        &before(&identify_self()),
        Some(identify_self()),
    );
    let out = host
        .command(&UP)
        .env("SMIX_RUNNER_PORT", port.to_string())
        .env("SMIX_RUNNER_PROJECT", &project)
        .env("SMIX_RUNNER_UP_TIMEOUT_SECS", "30")
        .output()
        .expect("smix runs");
    let pids = stop_the_xcodebuilds(&host, &stop);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let record = recorded(&host);
    assert_eq!(record["runner"]["pid"], pids[0], "{record}");
    assert_eq!(record["booted"]["pid"], std::process::id(), "{record}");
}

/// A cycle is cut off while its runner has not answered yet: the capsule
/// names that runner already and is taken down with it.
#[test]
fn a_capsule_whose_cycle_was_cut_off_is_taken_down() {
    let host = host("capsule-cycle-cut");
    std::fs::write(host.at("on"), "").expect("the simulator is on");
    let project = host.dir.path().join("SmixRunner.xcodeproj");
    std::fs::create_dir_all(&project).expect("a project to name");
    let (started, stop) = an_xcodebuild_that_waits(&host);
    // nothing ever answers
    let (port, _) = a_runner_once_xcodebuild_starts(host.dir.path().join("never"));
    let runner = Runner::recorded_on(&host, port);
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true }).expect("a boot of smix's");
    let was = runner.launcher.proc.pid;
    capsule(&host, port, &runner.launcher.proc, None);
    let mut cycle = host
        .command(&["runner", "cycle", "--runner-port", &port.to_string()])
        .env("SMIX_RUNNER_PROJECT", &project)
        .env("SMIX_RUNNER_UP_TIMEOUT_SECS", "30")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("smix starts");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let began = std::time::Instant::now();
        // the stand-in has written its pid down once `started` is there
        let named = recorded(&host)["runner"]["pid"] != was && started.exists();
        if named || began >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    cycle.kill().expect("cut it off");
    cycle.wait().expect("it ends");
    let named: ProcIdentity =
        serde_json::from_value(recorded(&host)["runner"].clone()).expect("a runner");
    let down = run(&host, &DOWN, port);
    let gone = !smix_lease::holder::probe_checked(&named)
        .expect("read")
        .identity_matches;
    let pids = stop_the_xcodebuilds(&host, &stop);
    assert_ne!(named.pid, was, "{}", text(&down));
    assert_eq!(pids, [named.pid]);
    assert_eq!(down.status.code(), Some(0), "{}", text(&down));
    assert!(gone, "the runner it started was left: {}", text(&down));
}

/// The runner that answers the port came up after both looks, during the
/// capture's start: `up` started none, and takes none for its own. One that
/// began as the capsule's and ended meanwhile does not vouch for the next.
#[test]
fn a_runner_that_answers_already_is_not_taken_into_the_capsule() {
    for goes_on in [false, true] {
        let host = host("capsule-up-answered");
        executable(&host.dir.path().join("bin/pgrep"), "#!/bin/sh\nexit 1\n");
        std::fs::write(host.at("on"), "").expect("the simulator is on");
        let up = host.dir.path().join("answers");
        std::fs::write(&up, "").expect("the runner answers");
        let (port, _) = a_runner_once_xcodebuild_starts(up);
        let runner = Runner::recorded_on(&host, port);
        let leases = LeaseDir::at(host.machine.join("leases"));
        add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true }).expect("a boot");
        let ledger = smix_lease::store::read(&leases, SIMULATOR)
            .expect("read")
            .expect("a ledger");
        smix_lease::store::retain_resources(&leases, SIMULATOR, |row| {
            !matches!(row, Resource::Runner { .. })
        })
        .expect("no runner yet");
        let mut first = goes_on.then(|| Runner::recorded_on(&host, port));
        if let Some(first) = &first {
            capsule(&host, port, &first.launcher.proc, None);
        }
        let (capture, asked) = a_capture_server(move |start| {
            if start {
                drop(first.take());
                smix_lease::store::write(&leases, &ledger).expect("the runner is recorded");
                ("200 OK", r#"{"rollbackToken":"t"}"#)
            } else {
                ("500 Internal Server Error", "made up")
            }
        });
        let with_capture = &UP[..UP.len() - 1];
        let out = host
            .command(with_capture)
            .env("SMIX_RUNNER_PORT", port.to_string())
            .env("SMIX_CAPTURE_ENDPOINT", capture)
            .output()
            .expect("smix runs");
        names_the_runner(&out, &runner);
        let said = text(&out);
        assert!(said.contains("capture rollback for"), "{said}");
        assert!(!said.contains("nothing was started"), "{said}");
        let asked = asked.load(Ordering::SeqCst);
        assert_eq!(asked, 2, "a start and a rollback: {said}");
        assert!(runner.launcher.runs(), "{said}");
        assert_eq!(capsule_file(&host).exists(), goes_on, "{said}");
    }
}

/// Another `capsule up` finishes while this one starts its capture: the
/// capsule goes on as that one made it, its boot included.
#[test]
fn a_capsule_that_came_up_beside_this_one_keeps_its_boot() {
    let host = host("capsule-up-beside");
    executable(&host.dir.path().join("bin/pgrep"), "#!/bin/sh\nexit 1\n");
    std::fs::write(host.at("on"), "").expect("the simulator is on");
    let up = host.dir.path().join("answers");
    std::fs::write(&up, "").expect("the runner answers");
    let (port, _) = a_runner_once_xcodebuild_starts(up);
    let runner = Runner::recorded_on(&host, port);
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true }).expect("a boot");
    let ledger = smix_lease::store::read(&leases, SIMULATOR)
        .expect("read")
        .expect("a ledger");
    smix_lease::store::retain_resources(&leases, SIMULATOR, |row| {
        !matches!(row, Resource::Runner { .. })
    })
    .expect("no runner yet");
    capsule(&host, port, &runner.launcher.proc, Some(identify_self()));
    let file = capsule_file(&host);
    let later = host.machine.join("later.json");
    std::fs::rename(&file, &later).expect("no capsule yet");
    let (capture, _) = a_capture_server(move |_| {
        smix_lease::store::write(&leases, &ledger).expect("its runner is recorded");
        std::fs::rename(&later, &file).expect("and its capsule");
        ("200 OK", r#"{"rollbackToken":"t"}"#)
    });
    let out = host
        .command(&UP[..UP.len() - 1])
        .env("SMIX_RUNNER_PORT", port.to_string())
        .env("SMIX_CAPTURE_ENDPOINT", capture)
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let record = recorded(&host);
    let its = runner.launcher.proc.pid;
    assert_eq!(record["runner"]["pid"], its, "{record}");
    assert_eq!(record["booted"]["pid"], std::process::id(), "{record}");
}

/// A capture server that answers each request with what `answer` says of it,
/// told whether it is a start; its address, and how many came.
fn a_capture_server(
    mut answer: impl FnMut(bool) -> (&'static str, &'static str) + Send + 'static,
) -> (String, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let port = serving(move |incoming| {
        for mut sock in incoming {
            let mut scratch = [0u8; 2048];
            let n = sock.read(&mut scratch).unwrap_or(0);
            count.fetch_add(1, Ordering::SeqCst);
            let start = String::from_utf8_lossy(&scratch[..n]).contains("capture/start");
            let (status, body) = answer(start);
            let _ = write!(sock, "HTTP/1.0 {status}\r\n\r\n{body}");
        }
    });
    (format!("http://127.0.0.1:{port}"), asked)
}

/// The simulator goes off while the capture is being stopped. Whatever is on
/// by then is not the capsule's.
#[test]
fn a_boot_that_ends_during_the_capture_s_stop_is_not_shut_down() {
    let host = host("capsule-down-boot-ends");
    let runner = Runner::recorded(&host);
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true }).expect("a boot of smix's");
    let simulator = StandIn::called("a-simulator", &host.machine);
    let booted = simulator.proc.clone();
    let mut simulator = Some(simulator);
    let (capture, asked) = a_capture_server(move |_| {
        drop(simulator.take());
        ("200 OK", "{}")
    });
    capsule(&host, runner.port, &runner.launcher.proc, Some(booted));
    let mut record = recorded(&host);
    record["no_capture"] = false.into();
    record["capture_endpoint"] = capture.into();
    std::fs::write(capsule_file(&host), record.to_string()).expect("write the record");
    let out = run(&host, &DOWN, runner.port);
    let said = text(&out);
    assert_eq!(asked.load(Ordering::SeqCst), 1, "{said}");
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(
        said.contains("the boot `capsule up` made has ended"),
        "{said}"
    );
    assert_eq!(acts(&host), [""; 0], "{said}");
    assert!(!capsule_file(&host).exists(), "{said}");
}

/// Whichever runner the ledger names by the time the capsule is recorded, its
/// own is the one it started. What an unreadable record held is not guessed.
#[test]
fn a_capsule_names_the_runner_it_started_over_a_record_that_does_not_read() {
    let host = host("capsule-up-own-runner");
    std::fs::write(host.at("on"), "").expect("the simulator is on");
    let project = host.dir.path().join("SmixRunner.xcodeproj");
    std::fs::create_dir_all(&project).expect("a project to name");
    let (started, stop) = an_xcodebuild_that_waits(&host);
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, SIMULATOR, Resource::Booted { by_us: true }).expect("a boot of smix's");
    set_holder(&leases, SIMULATOR, before(&identify_self())).expect("its holder");
    let file = capsule_file(&host);
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("the records' directory");
    std::fs::write(&file, "{").expect("damage it");
    let (port, _) = runner_that(move |_, _, _| {
        let ledger = smix_lease::store::read(&leases, SIMULATOR);
        let mut rows = ledger.expect("read").into_iter().flat_map(|l| {
            let rows: Vec<Resource> = l.known_resources().cloned().collect();
            rows
        });
        let row = rows.find_map(|row| match row {
            Resource::Runner {
                port, bundle, log, ..
            } => Some(Resource::Runner {
                port,
                bundle,
                log,
                proc: identify_self(),
            }),
            _ => None,
        });
        if !started.exists() {
            return Answer::new("503 Service Unavailable", "{}");
        }
        if let Some(row) = row {
            add_resource(&leases, SIMULATOR, row).expect("another runner is recorded");
        }
        let version = env!("CARGO_PKG_VERSION");
        Answer::new(
            "200 OK",
            format!(r#"{{"ok":true,"runnerVersion":"{version}"}}"#),
        )
    });
    let out = host
        .command(&UP)
        .env("SMIX_RUNNER_PORT", port.to_string())
        .env("SMIX_RUNNER_PROJECT", &project)
        .env("SMIX_RUNNER_UP_TIMEOUT_SECS", "30")
        .output()
        .expect("smix runs");
    let pids = stop_the_xcodebuilds(&host, &stop);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(
        said.contains("an earlier capsule's record does not read"),
        "{said}"
    );
    let record = recorded(&host);
    assert_eq!(record["runner"]["pid"], pids[0], "{record}");
    assert!(record["booted"].is_null(), "{record}");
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
