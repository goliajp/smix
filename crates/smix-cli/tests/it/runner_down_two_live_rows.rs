//! Two devices whose ledgers each record a running runner on one port, and
//! the commands that name one of them.
//!
//! `runner down --device` looked its runner up by the port it is on, found
//! two and stopped there, in a sentence that said to name a device. Here
//! every ledger is in a machine directory of the test's own, every process
//! recorded is a script the test starts, the identifiers are made up and
//! the port is one the system gave the test.

use super::a_scope_is_taken_in_turn::{smix, text};
use super::host_state_is_read_back::{a_workspace, result_with, verified};
use serde_json::{Value, json};
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use std::path::Path;
use std::process::{Child, Command, Output};
use std::time::Duration;

const A: &str = "0D0D0D0D-1111-2222-3333-00000000000A";
const B: &str = "0D0D0D0D-1111-2222-3333-00000000000B";

/// A script that waits until it is interrupted, and how a ledger names it.
struct StandIn {
    child: Child,
    proc: ProcIdentity,
}

impl StandIn {
    fn called(name: &str, dir: &Path) -> Self {
        let script = dir.join(name);
        std::fs::write(
            &script,
            "trap 'exit 0' INT TERM\nwhile :; do sleep 0.05; done\n",
        )
        .expect("the disposable directory is writable");
        let child = Command::new("/bin/sh")
            .arg(&script)
            .spawn()
            .expect("start the stand-in");
        // between fork and exec the child's command line is still this test's
        let started = std::time::Instant::now();
        let proc = loop {
            let id = smix_lease::holder::identify_checked(child.id())
                .expect("the table answers")
                .expect("identify the stand-in");
            if id.cmd.contains(name) || started.elapsed() > Duration::from_secs(10) {
                break id;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(proc.cmd.contains(name), "{proc:?}");
        StandIn { child, proc }
    }

    fn runs(&self) -> bool {
        smix_lease::holder::probe_checked(&self.proc)
            .expect("the table answers")
            .identity_matches
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn leases(m: &Path) -> LeaseDir {
    LeaseDir::at(m.join("leases"))
}

fn runner_on(m: &Path, udid: &str, port: u16, proc: &ProcIdentity) {
    smix_lease::store::add_resource(
        &leases(m),
        udid,
        Resource::Runner {
            port,
            proc: proc.clone(),
            bundle: Some("dev.fixture".into()),
            log: None,
        },
    )
    .expect("record the runner");
}

fn rows_of(m: &Path, udid: &str) -> usize {
    smix_lease::store::read(&leases(m), udid)
        .expect("the ledger reads")
        .map_or(0, |l| l.known_resources().count())
}

fn registered(m: &Path) {
    for (alias, udid) in [("sim-a", A), ("sim-b", B)] {
        smix_simctl::registry::SimRegistry::register(
            &m.join("devices"),
            alias,
            smix_simctl::registry::RegisteredSim {
                device_name: alias.into(),
                udid: udid.into(),
                runtime: String::new(),
                device_type: String::new(),
                avd_name: None,
                locale: None,
                runner_port: None,
                kind: smix_simctl::registry::DeviceKind::Simulator,
                destructive_opt_in: Default::default(),
            },
        )
        .expect("register on the disposable machine");
    }
}

fn command(m: &Path, args: &[&str]) -> Command {
    let mut c = smix(m, args);
    c.env("HOME", m)
        .env_remove("SMIX_RUNNER_PORT")
        .current_dir(m);
    c
}

fn down(m: &Path, device: &str) -> Value {
    result_with(
        command(m, &["runner", "down", "--device", device]),
        "runner down",
        &[],
    )
}

fn ran(m: &Path, args: &[&str]) -> Output {
    command(m, args).output().expect("smix runs")
}

// red when a down by device looks its runner up by the port it is on
#[test]
fn each_of_two_runners_on_one_port_is_stopped_by_its_device() {
    let (m, port) = a_workspace("two-rows");
    registered(&m);
    let a = StandIn::called("xcodebuild-a", &m);
    let b = StandIn::called("xcodebuild-b", &m);
    runner_on(&m, A, port.port(), &a.proc);
    runner_on(&m, B, port.port(), &b.proc);

    let said = down(&m, "sim-a");
    assert!(!a.runs() && b.runs(), "{said}");
    assert_eq!((rows_of(&m, A), rows_of(&m, B)), (0, 1), "{said}");
    assert_eq!(
        said["after"],
        json!({ "port": port.port(), "recorded": false, "answers": null, "forward": null }),
        "{said}"
    );
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["readOutcome"], "unread", "{said}");
    assert_eq!(
        said["why"],
        format!(
            "the port could not speak for this runner: the ledger also records {B}'s runner on \
             port {port} (pid {}, running), so what answers there was not asked. The runner \
             process recorded for {A} has ended and its row is gone from the ledger.",
            b.proc.pid
        ),
        "{said}"
    );

    let said = down(&m, "sim-b");
    assert!(!b.runs(), "{said}");
    assert_eq!(rows_of(&m, B), 0, "{said}");
    verified(&said);
}

/// A stop whose own process still runs is not said to have ended, whoever
/// else is on the port: the row of a process that is no `xcodebuild` is
/// dropped without ending it.
#[test]
fn a_recorded_process_the_stop_left_running_is_said() {
    let (m, port) = a_workspace("two-rows-left");
    registered(&m);
    let a = StandIn::called("some-other-tool", &m);
    let b = StandIn::called("xcodebuild-b", &m);
    runner_on(&m, A, port.port(), &a.proc);
    runner_on(&m, B, port.port(), &b.proc);

    let said = down(&m, "sim-a");
    assert!(a.runs() && b.runs(), "{said}");
    assert_eq!(said["readOutcome"], "differs", "{said}");
    assert_eq!(
        said["why"],
        format!(
            "the process recorded for {A} (pid {}) still runs",
            a.proc.pid
        ),
        "{said}"
    );
}

#[test]
fn a_third_device_s_broken_ledger_leaves_the_port_unasked() {
    let (m, port) = a_workspace("two-rows-broken");
    registered(&m);
    let a = StandIn::called("xcodebuild-a", &m);
    runner_on(&m, A, port.port(), &a.proc);
    std::fs::write(m.join("leases").join(format!("{B}.json")), "{not json").expect("break it");

    let said = down(&m, "sim-a");
    assert!(!a.runs(), "{said}");
    assert!(said["after"]["answers"].is_null(), "{said}");
    assert_eq!(said["readOutcome"], "unread", "{said}");
    let why = said["why"].as_str().expect("a reason");
    assert!(
        why.starts_with(&format!(
            "the port could not speak for this runner: the ledger of {B} could not be read ("
        )) && why.contains(&format!(
            "so whether another runner holds port {port} is not known, and the port was not \
             asked. The runner process recorded for {A} has ended"
        )),
        "{why}"
    );
}

// red when the consent for an unrecorded runner ends one recorded for
// another device
#[test]
fn a_device_with_no_record_and_a_port_of_another_s_stops_nothing() {
    let (m, port) = a_workspace("two-rows-unrecorded");
    registered(&m);
    let b = StandIn::called("xcodebuild-b", &m);
    runner_on(&m, B, port.port(), &b.proc);

    let port_text = port.to_string();
    let mut args = vec!["runner", "down", "--device", "sim-a", "--runner-port"];
    args.extend([port_text.as_str(), "--include-unrecorded"]);
    let out = ran(&m, &args);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!(
            "no runner is recorded for sim-a, and port {port} is recorded for {B}'s runner (pid \
             {}) — nothing was stopped. --include-unrecorded ends a runner no device is recorded \
             for; {B}'s is stopped with smix runner down --device {B}.",
            b.proc.pid
        )),
        "{said}"
    );
    assert!(b.runs(), "{said}");
    assert_eq!(rows_of(&m, B), 1, "{said}");
}

// red when the refusal for a port two runners are on names no way out
#[test]
fn a_port_two_runners_are_on_is_refused_with_the_command_for_each() {
    let (m, port) = a_workspace("two-rows-port");
    let a = StandIn::called("xcodebuild-a", &m);
    let b = StandIn::called("xcodebuild-b", &m);
    runner_on(&m, A, port.port(), &a.proc);
    runner_on(&m, B, port.port(), &b.proc);
    let port_text = port.to_string();
    for verb in ["down", "cycle", "supervise"] {
        let out = ran(&m, &["runner", verb, "--runner-port", &port_text]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{verb}: {said}");
        for part in [
            format!("2 running runners on port {port}"),
            format!("`smix runner down --device {A}`, `smix runner down --device {B}`"),
        ] {
            assert!(said.contains(&part), "{verb}: {part:?} is missing:\n{said}");
        }
    }
    assert!(a.runs() && b.runs());
}
