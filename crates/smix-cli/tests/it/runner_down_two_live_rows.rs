//! Two devices whose ledgers each record a running runner on one port, and
//! the commands that name one of them.
//!
//! `runner down --device` looked its runner up by the port it is on, found
//! two and stopped there, in a sentence that said to name a device. Here
//! every ledger is in a machine directory of the test's own, every process
//! recorded is a script the test starts, the identifiers are made up and
//! the port is one the system gave the test.

use super::a_scope_is_taken_in_turn::{smix, text};
use super::a_simulator_change_is_read_back::SIMULATOR;
use super::host_state_is_read_back::{a_workspace, result_with, verified};
use serde_json::{Value, json};
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Output};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const A: &str = "0D0D0D0D-1111-2222-3333-00000000000A";
const B: &str = "0D0D0D0D-1111-2222-3333-00000000000B";

/// A script that waits until it is interrupted, and how a ledger names it.
pub(super) struct StandIn {
    child: Child,
    pub(super) proc: ProcIdentity,
}

impl StandIn {
    pub(super) fn called(name: &str, dir: &Path) -> Self {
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

    pub(super) fn runs(&self) -> bool {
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

pub(super) fn rows_of(m: &Path, udid: &str) -> usize {
    smix_lease::store::read(&leases(m), udid)
        .expect("the ledger reads")
        .map_or(0, |l| l.known_resources().count())
}

pub(super) fn registered(m: &Path) {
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

// red when a device with no record is taken down by what its port records
#[test]
fn a_device_with_no_record_leaves_the_dead_row_of_another_on_the_port() {
    let (m, port) = a_workspace("two-rows-dead");
    registered(&m);
    let mut b = StandIn::called("xcodebuild-b", &m);
    runner_on(&m, B, port.port(), &b.proc);
    b.child.kill().expect("B's process ends");
    b.child.wait().expect("and is gone");

    let port_text = port.to_string();
    let mut args = vec!["runner", "down", "--device", "sim-a", "--runner-port"];
    args.extend([port_text.as_str(), "--include-unrecorded"]);
    let out = ran(&m, &args);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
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

/// A listener that answers `/health` as a runner does and keeps the lines
/// it was sent: a cycle asks a runner to restart itself only after that.
fn a_listening_runner() -> (u16, Arc<Mutex<Vec<String>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    let port = super::plain_runner::stand_in::serving(move |incoming| {
        for mut sock in incoming {
            let mut scratch = [0u8; 2048];
            let n = sock.read(&mut scratch).unwrap_or(0);
            let line = String::from_utf8_lossy(&scratch[..n]);
            log.lock()
                .expect("the request log")
                .push(line.lines().next().unwrap_or("").to_string());
            let _ = write!(
                sock,
                "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{{\"ok\":true}}"
            );
        }
    });
    (port, asked)
}

// red when a cycle by device looks its runner up by port, and, past that,
// when it asks whatever answers on the port to restart itself
#[test]
fn a_cycle_by_device_sends_nothing_to_a_port_another_runner_is_recorded_on() {
    let (m, _) = a_workspace("two-rows-cycle");
    registered(&m);
    let (port, asked) = a_listening_runner();
    let a = StandIn::called("xcodebuild-a", &m);
    let b = StandIn::called("xcodebuild-b", &m);
    runner_on(&m, A, port, &a.proc);
    runner_on(&m, B, port, &b.proc);

    let out = ran(&m, &["runner", "cycle", "--device", "sim-a"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let sentence = format!(
        "port {port} is also recorded for {B}'s runner (pid {}), so what answers there may not \
         be {A}'s runner — nothing was cycled. `smix runner down --device {A}` stops {A}'s, and \
         `smix runner up --device {A} --app <bundle-id> --runner-port <port>` starts it on a \
         free port. {A}'s own \
         runner was left as it is.",
        b.proc.pid
    );
    assert!(said.contains(&sentence), "{said}");
    assert!(a.runs() && b.runs(), "{said}");
    assert_eq!(
        *asked.lock().expect("the request log"),
        Vec::<String>::new()
    );
}

/// A capsule whose simulator shares its runner's port with another one.
#[test]
fn a_capsule_down_stops_its_own_runner_and_leaves_another_on_the_port() {
    let host = super::a_device_change_is_read_back::Host::new("two-rows-capsule");
    host.xcrun(&super::a_simulator_change_is_read_back::simulator(&host));
    let (_, port) = a_workspace("two-rows-capsule-port");
    super::a_runner_or_a_capsule_changed_is_read_back::a_capsule(&host, port.port());
    let m = &host.machine;
    let a = StandIn::called("xcodebuild-a", m);
    let b = StandIn::called("xcodebuild-b", m);
    runner_on(m, SIMULATOR, port.port(), &a.proc);
    runner_on(m, B, port.port(), &b.proc);

    let out = host.run(&["capsule", "down", "--device", SIMULATOR, "--json"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(!a.runs() && b.runs(), "{said}");
    assert_eq!((rows_of(m, SIMULATOR), rows_of(m, B)), (0, 1), "{said}");
    let result = super::a_json_answer_is_one_object::object(&out, "capsule down");
    assert!(result["after"]["answers"].is_null(), "{result}");
    let why = result["why"].as_str().expect("a reason");
    assert!(
        why.contains(&format!("the ledger also records {B}'s runner on it")),
        "{why}"
    );
}

/// A capsule only a file of an earlier smix names is nothing this command
/// stopped, so the port in it is asked whoever else is recorded there, and a
/// runner that answers is said with the command that stops it.
#[test]
fn a_port_an_old_capsule_file_names_is_asked_though_another_is_recorded_on_it() {
    let mut downs = 0;
    for broken in [false, true] {
        let (port, asked) = a_listening_runner();
        let host = super::a_device_change_is_read_back::Host::new("two-rows-old-capsule");
        host.xcrun(&super::a_simulator_change_is_read_back::simulator(&host));
        super::a_runner_or_a_capsule_changed_is_read_back::an_old_record(&host, port);
        let m = &host.machine;
        let b = StandIn::called("xcodebuild-b", m);
        runner_on(m, B, port, &b.proc);
        let way_out = if broken {
            std::fs::write(m.join("leases").join(format!("{B}.json")), "{not json")
                .expect("break it");
            format!("smix runner down --runner-port {port} --include-unrecorded")
        } else {
            format!("`smix runner down --device {B}`")
        };

        let out = host
            .command(&["capsule", "down", "--device", SIMULATOR, "--json"])
            .env_remove("SMIX_RUNNER_PORT")
            .output()
            .expect("smix runs");
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        let result = super::a_json_answer_is_one_object::object(&out, "capsule down");
        assert_eq!(result["after"]["answers"], true, "{result}");
        let why = result["why"].as_str().expect("a reason");
        assert!(
            why.contains(&format!("port {port} still answers /health")) && why.contains(&way_out),
            "{why}"
        );
        assert!(b.runs(), "{said}");
        let asked = asked.lock().expect("the request log").clone();
        assert!(
            !asked.is_empty() && asked.iter().all(|a| a.starts_with("GET /health")),
            "{asked:?}"
        );
        downs += 1;
    }
    assert_eq!(downs, 2);
}

/// What a task left is closed ledger by ledger: the runner its own ledger
/// names, and not the other one on the port.
#[test]
fn a_cleanup_closes_the_runner_of_the_ledger_it_is_closing() {
    const TASK: &str = "two-rows-task";
    let host = super::a_device_change_is_read_back::Host::new("two-rows-cleanup");
    host.xcrun(&super::a_simulator_change_is_read_back::simulator(&host));
    let (_, port) = a_workspace("two-rows-cleanup-port");
    let m = &host.machine;
    let a = StandIn::called("xcodebuild-a", m);
    let b = StandIn::called("xcodebuild-b", m);
    for (udid, proc) in [(SIMULATOR, &a.proc), (B, &b.proc)] {
        runner_on(m, udid, port.port(), proc);
        let gone = super::host_state_is_read_back::a_process_that_has_ended();
        smix_lease::store::set_holder(&leases(m), udid, gone).expect("the holder is gone");
    }

    let at = "2026-01-01T00:00:00+00:00";
    smix_lease::owners::note(&leases(m), SIMULATOR, "runner", TASK, at).expect("whose it is");
    let out = host.run(&["cleanup", "--owner", TASK]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(!a.runs() && b.runs(), "{said}");
    assert_eq!((rows_of(m, SIMULATOR), rows_of(m, B)), (0, 1), "{said}");
    assert!(
        said.contains(&format!(
            "runner on port {port}: stopped SIGINT-first; its row was dropped, and the port was \
             not asked: {B}'s runner is also recorded on it"
        )),
        "{said}"
    );
}

/// Another session holds the other device, not the one being cleaned up: a
/// port the two share does not make it a reason to leave this one.
#[test]
fn a_cleanup_is_not_stopped_by_a_scope_of_the_other_device_on_the_port() {
    const TASK: &str = "two-rows-scoped-task";
    let host = super::a_device_change_is_read_back::Host::new("two-rows-scope");
    host.xcrun(&super::a_simulator_change_is_read_back::simulator(&host));
    let (_, port) = a_workspace("two-rows-scope-port");
    let m = &host.machine;
    let gone = super::host_state_is_read_back::a_process_that_has_ended;
    let b = StandIn::called("xcodebuild-b", m);
    runner_on(m, SIMULATOR, port.port(), &gone());
    runner_on(m, B, port.port(), &b.proc);
    smix_lease::store::set_holder(&leases(m), SIMULATOR, gone()).expect("the holder is gone");
    let at = "2026-01-01T00:00:00+00:00";
    smix_lease::owners::note(&leases(m), SIMULATOR, "runner", TASK, at).expect("whose it is");
    for scope in [
        &["lease", "scope", "theirs", "--device", B][..],
        &["lease", "acquire", "--scope", "theirs", "--holder", "them"],
    ] {
        let out = host.run(scope);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    }

    let out = host.run(&["cleanup", "--owner", TASK]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(b.runs(), "{said}");
    assert_eq!((rows_of(m, SIMULATOR), rows_of(m, B)), (0, 1), "{said}");
}

/// A command that takes a device settles what its last holder left, and the
/// port in that ledger is another device's by now.
// red when the lease's settling looks the runner up by its port
#[test]
fn a_command_that_takes_a_device_leaves_the_other_runner_on_its_old_port() {
    let host = super::a_device_change_is_read_back::Host::new("two-rows-settled");
    host.xcrun(&super::a_simulator_change_is_read_back::simulator(&host));
    let (_, port) = a_workspace("two-rows-settled-port");
    let m = &host.machine;
    let gone = super::host_state_is_read_back::a_process_that_has_ended;
    let b = StandIn::called("xcodebuild-b", m);
    runner_on(m, SIMULATOR, port.port(), &gone());
    runner_on(m, B, port.port(), &b.proc);
    smix_lease::store::set_holder(&leases(m), SIMULATOR, gone()).expect("the holder is gone");

    let out = host.run(&["sim", "keychain-reset", "--device", SIMULATOR]);
    let said = text(&out);
    assert!(b.runs(), "{said}");
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!((rows_of(m, SIMULATOR), rows_of(m, B)), (0, 1), "{said}");
    assert!(
        said.contains(&format!(
            "settled first: runner on port {port}: launcher already exited; its row was dropped, \
             and the port was not asked: {B}'s runner is also recorded on it"
        )),
        "{said}"
    );
}

/// What a refusal prints to look by hand runs as it is printed, with the
/// ledger that did not read named and with none to name.
// red when the words for the device are put after `--device`
#[test]
fn the_commands_a_refused_port_gives_run_as_printed() {
    let mut ran = Vec::new();
    for named in [true, false] {
        let host = super::a_device_change_is_read_back::Host::new("port-advice");
        host.xcrun(&super::a_simulator_change_is_read_back::simulator(&host));
        std::fs::create_dir_all(host.dir.path().join(".smix")).expect("the temp dir is writable");
        let (_, port) = a_workspace("port-advice-port");
        let m = &host.machine;
        if named {
            std::fs::create_dir_all(m.join("leases")).expect("the ledgers");
            let broken = m.join("leases").join(format!("{SIMULATOR}.json"));
            std::fs::write(broken, "{not json").expect("break it");
        } else {
            std::fs::write(m.join("leases"), "no directory").expect("ledgers that do not list");
        }
        let out = host.run(&["runner", "down", "--runner-port", &port.to_string()]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains("who holds the device behind port"), "{said}");
        let (_, advice) = said.split_once("Check by hand: ").expect("the advice");
        for command in advice.split('`').skip(1).step_by(2) {
            let words: Vec<&str> = command.split(' ').collect();
            let out = match words.as_slice() {
                ["smix", args @ ..] => host.run(args),
                _ => Command::new("/bin/sh")
                    .args(["-c", command])
                    .output()
                    .expect("sh runs"),
            };
            // `smix status` ran and says the same ledger does not read
            let looked = match words[0] {
                "smix" => out.status.code() == Some(1) && text(&out).contains("could not be"),
                _ => out.status.success(),
            };
            assert!(looked, "{command}: {}", text(&out));
            ran.push(words[..words.len().min(3)].join(" "));
        }
    }
    assert_eq!(ran.len(), 3, "{ran:?}");
    assert_eq!(ran[0], "smix status --device");
    assert!(ran[1].starts_with("cat "), "{ran:?}");
    assert_eq!(ran[2], "smix status");
}
