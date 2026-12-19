//! `runner supervise --device`: the supervisor of one device's runner, when
//! another device is recorded on the port by then.
//!
//! The runner it watches has ended, the other device's is a script of the
//! test's own, and the port is a listener that keeps every line it is sent.
#![cfg(unix)]

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::host_state_is_read_back::a_process_that_has_ended;
use super::runner_cycle_restarts_a_runner_that_cannot_soft_cycle::{
    a_runner_once_xcodebuild_starts, an_xcodebuild_that_waits, stop_the_xcodebuilds,
};
use super::runner_down_two_live_rows::{StandIn, rows_of};
use smix_lease::store::{LeaseDir, add_resource};
use smix_lease::{ProcIdentity, Resource};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ExitStatus};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const OTHER: &str = "0D0D0D0D-1111-2222-3333-00000000000B";
const MARKER: &str = "** TEST INTERRUPTED **";

/// A listener that answers every request with a 503, as a runner that is
/// still coming up does, and keeps the line of each.
fn a_port_that_keeps_what_it_is_asked() -> (u16, Arc<Mutex<Vec<String>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    let port = super::plain_runner::stand_in::serving(move |incoming| {
        for mut sock in incoming {
            let mut scratch = [0u8; 2048];
            let n = sock.read(&mut scratch).unwrap_or(0);
            let said = String::from_utf8_lossy(&scratch[..n]);
            log.lock()
                .expect("the request log")
                .push(said.lines().next().unwrap_or("").to_string());
            let _ = write!(
                sock,
                "HTTP/1.1 503 X\r\nContent-Length: 12\r\nConnection: close\r\n\r\n{{\"ok\":false}}"
            );
        }
    });
    (port, asked)
}

struct Supervised {
    host: Host,
    port: u16,
}

impl Supervised {
    /// [`SIMULATOR`], whose runner on `port` has ended and left its log.
    fn on(tag: &str, port: u16) -> Self {
        let host = Host::new(tag);
        host.xcrun(&simulator(&host));
        std::fs::create_dir_all(host.dir.path().join(".smix")).expect("the temp dir is writable");
        let s = Supervised { host, port };
        std::fs::write(s.log(), "the runner came up\n").expect("the runner's log");
        s.record(SIMULATOR, port, &a_process_that_has_ended());
        s
    }

    fn log(&self) -> PathBuf {
        self.host.dir.path().join("runner.log")
    }

    fn leases(&self) -> LeaseDir {
        LeaseDir::at(self.host.machine.join("leases"))
    }

    fn record(&self, udid: &str, port: u16, proc: &ProcIdentity) {
        let row = Resource::Runner {
            port,
            proc: proc.clone(),
            bundle: Some("dev.fixture".into()),
            log: Some(self.log().display().to_string()),
        };
        add_resource(&self.leases(), udid, row).expect("record the runner");
    }

    fn another_device_s_runner(&self) -> StandIn {
        let other = StandIn::called("xcodebuild-b", &self.host.machine);
        self.record(OTHER, self.port, &other.proc);
        other
    }

    fn interrupted(&self) {
        let mut log = std::fs::OpenOptions::new()
            .append(true)
            .open(self.log())
            .expect("the runner's log");
        writeln!(log, "{MARKER}").expect("write the marker");
    }

    /// The supervisor, once it said it attached.
    fn supervisor(&self) -> Supervisor {
        let said = self.host.dir.path().join("supervise.log");
        let out = std::fs::File::create(&said).expect("its log");
        let project = self.host.dir.path().join("SmixRunner.xcodeproj");
        std::fs::create_dir_all(&project).expect("a project to name");
        let port = self.port.to_string();
        let args = ["runner", "supervise", "--device", SIMULATOR];
        let child = self
            .host
            .command(&[&args[..], &["--runner-port", &port]].concat())
            .env("SMIX_RUNNER_PROJECT", &project)
            .env("SMIX_RUNNER_UP_TIMEOUT_SECS", "30")
            .env_remove("SMIX_RUNNER_PORT")
            .stdout(out.try_clone().expect("the same log"))
            .stderr(out)
            .spawn()
            .expect("smix runs");
        let s = Supervisor { child, said };
        s.waited_for(|s| s.words().contains("attached"));
        s
    }
}

struct Supervisor {
    child: Child,
    said: PathBuf,
}

impl Supervisor {
    fn words(&self) -> String {
        std::fs::read_to_string(&self.said).unwrap_or_default()
    }

    fn waited_for(&self, there: impl Fn(&Self) -> bool) {
        let started = Instant::now();
        while !there(self) {
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "{}",
                self.words()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// How it ended, within `limit`.
    fn ended(&mut self, limit: Duration) -> ExitStatus {
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().expect("the child is this test's") {
                return status;
            }
            assert!(
                started.elapsed() < limit,
                "the supervisor still runs:\n{}",
                self.words()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// With the other device's runner on the port, `happens` ends the supervisor
/// with `sentence`; the port was sent nothing and the other runner is there.
fn ends_without_touching(
    tag: &str,
    happens: impl FnOnce(&Supervised),
    sentence: impl FnOnce(&Supervised, &StandIn) -> String,
) {
    let (port, asked) = a_port_that_keeps_what_it_is_asked();
    let s = Supervised::on(tag, port);
    let mut supervisor = s.supervisor();
    let other = s.another_device_s_runner();
    happens(&s);
    let status = supervisor.ended(Duration::from_secs(60));
    let said = supervisor.words();
    assert_eq!(status.code(), Some(1), "{said}");
    let sentence = sentence(&s, &other);
    assert!(said.contains(&sentence), "{sentence}\n{said}");
    assert!(!said.contains("RunnerCycled"), "{said}");
    assert_eq!(
        *asked.lock().expect("the request log"),
        Vec::<String>::new(),
        "{said}"
    );
    assert!(other.runs(), "{said}");
    assert_eq!(rows_of(&s.host.machine, OTHER), 1, "{said}");
}

fn shared(s: &Supervised, other: &StandIn) -> String {
    format!(
        "port {} is also recorded for {OTHER}'s runner (pid {}), so what answers there may not \
         be {SIMULATOR}'s runner — nothing was cycled.",
        s.port, other.proc.pid
    )
}

// red when a supervisor cycles the runner the ledgers have on its port
#[test]
fn an_interrupted_log_cycles_no_other_device_s_runner_on_the_port() {
    ends_without_touching("supervise-marker", Supervised::interrupted, shared);
}

// red when a supervisor asks the port without asking whose it is by now
#[test]
fn a_port_that_answers_badly_for_another_device_is_not_asked() {
    ends_without_touching("supervise-health", |_| {}, shared);
}

// red when a cycle is told before it is refused
#[test]
fn a_third_ledger_that_does_not_read_is_no_cycle_and_none_is_told() {
    let (port, asked) = a_port_that_keeps_what_it_is_asked();
    let s = Supervised::on("supervise-third", port);
    let mut supervisor = s.supervisor();
    let third = s.host.machine.join("leases").join("THIRD.json");
    std::fs::write(third, "{not json").expect("break it");
    s.interrupted();
    let status = supervisor.ended(Duration::from_secs(60));
    let said = supervisor.words();
    assert_eq!(status.code(), Some(1), "{said}");
    assert!(said.contains("nothing was cycled"), "{said}");
    assert!(!said.contains("RunnerCycled"), "{said}");
    let asked = asked.lock().expect("the request log");
    assert!(!asked.iter().any(|l| l.contains("cycle")), "{asked:?}");
}

#[test]
fn a_device_whose_row_is_gone_leaves_its_supervisor_nothing_to_cycle() {
    ends_without_touching(
        "supervise-gone",
        |s| {
            smix_lease::store::remove(&s.leases(), SIMULATOR).expect("it leaves the ledger");
            s.interrupted();
        },
        |_, _| format!("no runner is recorded for {SIMULATOR}, so there is none to supervise."),
    );
}

#[test]
fn a_runner_recorded_on_another_port_is_not_the_one_this_supervisor_watches() {
    let elsewhere = super::nobody_listens::nobody_listens().port();
    ends_without_touching(
        "supervise-moved",
        |s| {
            s.record(SIMULATOR, elsewhere, &a_process_that_has_ended());
            s.interrupted();
        },
        |s, _| {
            format!(
                "the runner recorded for {SIMULATOR} is on port {elsewhere}, and this \
                 supervisor was started for the one on port {} — nothing was cycled.",
                s.port
            )
        },
    );
}

// red when a watch goes on with the log of a runner that was replaced
#[test]
fn a_runner_started_in_the_place_of_the_watched_one_is_not_cycled() {
    let watched = a_process_that_has_ended();
    let mut reused = watched.clone();
    reused.started_at = "Fri Jan  2 00:00:00 1970".into();
    for (tag, now) in [
        ("supervise-replaced", a_process_that_has_ended()),
        ("supervise-pid-reused", reused),
    ] {
        let (port, asked) = a_port_that_keeps_what_it_is_asked();
        let s = Supervised::on(tag, port);
        s.record(SIMULATOR, port, &watched);
        let mut supervisor = s.supervisor();
        s.record(SIMULATOR, port, &now);
        s.interrupted();
        let status = supervisor.ended(Duration::from_secs(60));
        let said = supervisor.words();
        assert_eq!(status.code(), Some(1), "{said}");
        assert!(said.contains(&replaced(&watched, &now)), "{said}");
        assert!(!said.contains("RunnerCycled"), "{said}");
        let asked = asked.lock().expect("the request log");
        assert_eq!(*asked, Vec::<String>::new(), "{said}");
    }
}

fn replaced(watched: &ProcIdentity, now: &ProcIdentity) -> String {
    format!(
        "the runner recorded for {SIMULATOR} is another process by now (pid {}, started {}) than \
         the one this supervisor watches (pid {}, started {}) — the one there now is not cycled.",
        now.pid, now.started_at, watched.pid, watched.started_at
    )
}

// red when a soft recovery takes over whatever the ledger names after it
#[test]
fn a_runner_replaced_while_the_watched_one_recovered_is_not_taken_for_it() {
    let now = a_process_that_has_ended();
    let machine = Arc::new(Mutex::new(None::<Supervised>));
    let (seen, replacement) = (Arc::clone(&machine), now.clone());
    let port = super::plain_runner::stand_in::serving(move |incoming| {
        for mut sock in incoming {
            let mut scratch = [0u8; 2048];
            let n = sock.read(&mut scratch).unwrap_or(0);
            if scratch[..n].starts_with(b"POST /soft-cycle") {
                let s = seen.lock().expect("the machine");
                let s = s.as_ref().expect("it is set before the marker");
                s.record(SIMULATOR, s.port, &replacement);
            }
            let _ = write!(
                sock,
                "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{{\"ok\":true}}"
            );
        }
    });
    let s = Supervised::on("supervise-recovered", port);
    let watched = a_process_that_has_ended();
    s.record(SIMULATOR, port, &watched);
    let mut supervisor = s.supervisor();
    let log = s.log();
    *machine.lock().expect("the machine") = Some(s);
    let mut log = std::fs::OpenOptions::new()
        .append(true)
        .open(log)
        .expect("the log");
    writeln!(log, "{MARKER}").expect("write the marker");
    let status = supervisor.ended(Duration::from_secs(90));
    let said = supervisor.words();
    assert_eq!(status.code(), Some(1), "{said}");
    assert!(said.contains("runner soft-cycled"), "{said}");
    assert!(said.contains(&replaced(&watched, &now)), "{said}");
}

/// The way to a runner with no log is by its device: by its port, with the
/// recorded process gone, it would stop the other device's on that port.
// red when the sentence names the port
#[test]
fn a_runner_with_no_log_is_stopped_by_its_device() {
    let (port, _) = a_port_that_keeps_what_it_is_asked();
    let s = Supervised::on("supervise-no-log", port);
    let other = s.another_device_s_runner();
    let row = Resource::Runner {
        port,
        proc: a_process_that_has_ended(),
        bundle: Some("dev.fixture".into()),
        log: None,
    };
    add_resource(&s.leases(), SIMULATOR, row).expect("a row without its log");
    s.host.lsof_that_finds_nothing();
    let out = s.host.run(&["runner", "supervise", "--device", SIMULATOR]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let stop = format!("smix runner down --device {SIMULATOR}");
    assert!(said.contains(&format!("`{stop}` and")), "{said}");
    let words: Vec<&str> = stop.split(' ').skip(1).collect();
    let out = s.host.run(&words);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(other.runs(), "{}", text(&out));
    let rows = [SIMULATOR, OTHER].map(|udid| rows_of(&s.host.machine, udid));
    assert_eq!(rows, [0, 1], "{}", text(&out));
}

#[test]
fn a_supervisor_alone_on_its_port_cycles_its_own_device_s_runner() {
    let tools = Host::new("supervise-cycles-port");
    let started = tools.dir.path().join("started");
    let (port, asked) = a_runner_once_xcodebuild_starts(started.clone());
    let s = Supervised::on("supervise-cycles", port);
    let (theirs, stop) = an_xcodebuild_that_waits(&s.host);
    let claimed = smix_lease::store::record_claim(&s.leases(), SIMULATOR, "a made-up simulator");
    claimed.expect("claim it");
    let mut supervisor = s.supervisor();
    s.interrupted();
    supervisor.waited_for(|_| theirs.exists());
    std::fs::write(&started, "").expect("the port answers from now on");
    supervisor.waited_for(|s| s.words().contains("runner up: "));
    // it goes on with the runner it started: the port is asked only after
    // the ledger named that one
    let asked = || asked.lock().expect("the request log").len();
    let before = asked();
    supervisor.waited_for(|s| asked() > before || s.words().contains("another process"));
    let recorded = smix_lease::store::read(&s.leases(), SIMULATOR)
        .expect("the ledger reads")
        .and_then(|l| {
            l.known_resources().find_map(|r| match r {
                Resource::Runner { port, proc, .. } => Some((*port, proc.pid)),
                _ => None,
            })
        });
    let running = supervisor.child.try_wait().expect("this test's child");
    let pids = stop_the_xcodebuilds(&s.host, &stop);
    let said = supervisor.words();
    assert_eq!(pids.len(), 1, "{said}");
    assert_eq!(recorded, Some((port, pids[0])), "{said}");
    assert_eq!(running, None, "{said}");
    assert!(said.contains("\"event\":\"RunnerCycled\""), "{said}");
}

/// Typed by hand, so no row named it before, beside a simulator smix booted:
/// the ledger then has no holder but the one the restart wrote.
// red when the restart leaves the supervisor unrecorded, or as the device's holder
#[test]
fn a_supervisor_that_restarted_its_runner_is_ended_by_a_runner_down_typed_elsewhere() {
    let tools = Host::new("supervise-down-port");
    let started = tools.dir.path().join("started");
    let (port, asked) = a_runner_once_xcodebuild_starts(started.clone());
    let s = Supervised::on("supervise-down", port);
    let (theirs, stop) = an_xcodebuild_that_waits(&s.host);
    let up = a_process_that_has_ended();
    smix_lease::store::record_boot(&s.leases(), SIMULATOR, true).expect("smix booted it");
    smix_lease::store::set_holder(&s.leases(), SIMULATOR, up).expect("the command that did");
    let mut supervisor = s.supervisor();
    s.interrupted();
    supervisor.waited_for(|_| theirs.exists());
    std::fs::write(&started, "").expect("the port answers from now on");
    supervisor.waited_for(|s| s.words().contains("runner up: "));
    let asked = || asked.lock().expect("the request log").len();
    let before = asked();
    supervisor.waited_for(|_| asked() > before);
    let out = s
        .host
        .command(&["runner", "down", "--device", SIMULATOR])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let ended = supervisor.child.try_wait().expect("this test's child");
    let pids = stop_the_xcodebuilds(&s.host, &stop);
    let said = format!("{}\n{}", text(&out), supervisor.words());
    assert_eq!(pids.len(), 1, "{said}");
    let stopped = format!("stopping supervisor: pid={}", supervisor.child.id());
    assert!(said.contains(&stopped), "{said}");
    assert!(ended.is_some(), "the supervisor still runs: {said}");
    // the port is this test's listener and goes on answering, so how the
    // command ended says nothing here; what it ended does
    assert!(
        !said.contains("spawned pid="),
        "another sidecar was started: {said}"
    );
    assert_eq!(rows_of(&s.host.machine, SIMULATOR), 1, "{said}");
}

#[test]
fn a_supervisor_is_refused_a_port_that_is_not_the_device_s_and_an_android_device() {
    let recorded = super::nobody_listens::nobody_listens().port();
    let typed = super::nobody_listens::nobody_listens().port().to_string();
    let s = Supervised::on("supervise-refused", recorded);
    super::runner_down_two_live_rows::registered(&s.host.machine);
    let emulator = smix_simctl::registry::RegisteredSim {
        device_name: "an-emulator".into(),
        udid: "emulator-5998".into(),
        runtime: String::new(),
        device_type: String::new(),
        avd_name: None,
        locale: None,
        runner_port: None,
        kind: smix_simctl::registry::DeviceKind::Emulator,
        destructive_opt_in: Default::default(),
    };
    let registry = s.host.machine.join("devices");
    smix_simctl::registry::SimRegistry::register(&registry, "an-emulator", emulator)
        .expect("register it on the disposable machine");
    let mut refused = 0;
    for (args, sentence) in [
        (
            vec!["--device", SIMULATOR, "--runner-port", &typed],
            format!(
                "the runner recorded for {SIMULATOR} is on port {recorded}, not {typed} — \
                 nothing was supervised."
            ),
        ),
        (
            vec!["--device", OTHER],
            format!("no runner is recorded for {OTHER}, so there is none to supervise."),
        ),
        (
            vec!["--device", "an-emulator"],
            "runner supervise has no Android path.".into(),
        ),
    ] {
        let out = s.host.run(&[&["runner", "supervise"][..], &args].concat());
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains(&sentence), "{sentence}\n{said}");
        refused += 1;
    }
    assert_eq!(refused, 3);
}
