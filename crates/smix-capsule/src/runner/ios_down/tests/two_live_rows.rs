//! Two devices whose ledgers each record a running runner on one port: a
//! teardown that names a device ends that device's processes and nothing
//! else, and one that names only the port says how to name a device.
//!
//! Every process is a script of the test's own, so the stop goes through the
//! real signals; the port is never asked, and a probe of it panics unless a
//! case says otherwise.

use super::*;
use crate::runner::HealthRead;
use crate::runner::ios_down::named::down_unrecorded_asking;
use crate::runner::ios_down::unrecorded::PortSessions;
use crate::runner_view::Session;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

const A: &str = "TWO-ROWS-A";
const B: &str = "TWO-ROWS-B";

/// A script that waits until it is interrupted, under a name the teardown
/// reads in its command line.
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
        let deadline = Deadline::after(Duration::from_secs(10));
        let proc = loop {
            let look = deadline.look();
            let id = smix_lease::holder::identify_checked(child.id())
                .expect("the table answers")
                .expect("identify the stand-in");
            if id.cmd.contains(name) || deadline.passed_by(look) {
                break id;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(proc.cmd.contains(name), "{proc:?}");
        StandIn { child, proc }
    }

    fn runs(&self) -> bool {
        crate::runner_stop::running_recorded(&self.proc).expect("the table answers")
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Both devices' ledgers, their stand-ins and the port they share.
struct Two {
    dir: tempfile::TempDir,
    leases: LeaseDir,
    port: u16,
    a: StandIn,
    b: StandIn,
}

fn a_free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .expect("an ephemeral port")
        .port()
}

fn runner(port: u16, proc: &ProcIdentity) -> Resource {
    Resource::Runner {
        port,
        proc: proc.clone(),
        bundle: None,
        log: None,
    }
}

fn forward(port: u16, proc: &ProcIdentity) -> Resource {
    Resource::PortForward {
        local_port: port,
        device_port: port,
        proc: proc.clone(),
    }
}

impl Two {
    fn recorded(row: impl Fn(u16, &ProcIdentity) -> Resource) -> Self {
        let dir = tempfile::tempdir().expect("a disposable machine directory");
        let leases = LeaseDir::at(dir.path().join("leases"));
        let port = a_free_port();
        let [a, b] = ["xcodebuild-a", "xcodebuild-b"].map(|name| StandIn::called(name, dir.path()));
        for (udid, stand_in) in [(A, &a), (B, &b)] {
            add_resource(&leases, udid, row(port, &stand_in.proc)).expect("record the row");
        }
        Two {
            dir,
            leases,
            port,
            a,
            b,
        }
    }

    fn rows_of(&self, udid: &str) -> Vec<Resource> {
        read(&self.leases, udid)
            .expect("the ledger reads")
            .iter()
            .flat_map(|l| l.known_resources().cloned().collect::<Vec<_>>())
            .collect()
    }
}

type Ended = Result<Option<(u32, i64)>, DownError>;

/// `runner down --device udid`, where the port may not be asked.
fn down_of(two: &Two, udid: &str, consent: bool, take_over: bool) -> Ended {
    let mut send = |pid: u32, _: &str| -> Result<(), String> { panic!("signalled {pid}") };
    let mut probes = PortProbes {
        survey: &|port| panic!("the sessions on port {port} were asked for"),
        health_ok: &|port| panic!("port {port} was asked"),
        read_health: &|port| panic!("port {port} was asked"),
        signal: &mut send,
    };
    down_probing(two, udid, consent, take_over, &mut probes)
}

/// The same where the device is alone on its port, which is closed.
fn down_of_the_last(two: &Two, udid: &str) -> Ended {
    let mut send = |pid: u32, _: &str| -> Result<(), String> { panic!("signalled {pid}") };
    let mut probes = PortProbes {
        survey: &|_| PortSessions::default(),
        health_ok: &|_| false,
        read_health: &|_| HealthRead::Refused,
        signal: &mut send,
    };
    down_probing(two, udid, false, false, &mut probes)
}

fn down_probing(
    two: &Two,
    udid: &str,
    consent: bool,
    take_over: bool,
    probes: &mut PortProbes<'_>,
) -> Ended {
    let named = Named::Device(udid);
    down_impl(&two.leases, named, consent, take_over, None, probes).map(|s| s.runner)
}

fn ends_one_then_the_other(first: &str, second: &str) {
    let two = Two::recorded(runner);
    let (gone, kept) = if first == A {
        (&two.a, &two.b)
    } else {
        (&two.b, &two.a)
    };
    let ended = down_of(&two, first, false, false).expect("the named device's runner stops");
    assert_eq!(ended.map(|(pid, _)| pid), Some(gone.proc.pid));
    assert!(!gone.runs(), "{first}'s runner still runs");
    assert_eq!(two.rows_of(first), []);
    assert!(kept.runs(), "{second}'s runner was ended");
    assert_eq!(two.rows_of(second), [runner(two.port, &kept.proc)]);

    let ended = down_of_the_last(&two, second).expect("the other stops by its device too");
    assert_eq!(ended.map(|(pid, _)| pid), Some(kept.proc.pid));
    assert!(!kept.runs());
    assert_eq!(two.rows_of(second), []);
}

// red when a down by device looks its row up by the port the device is on
#[test]
fn a_down_by_device_stops_that_row_and_leaves_the_other() {
    ends_one_then_the_other(A, B);
}

#[test]
fn a_down_by_device_works_whichever_of_the_two_goes_first() {
    ends_one_then_the_other(B, A);
}

#[test]
fn a_down_by_device_with_a_forward_row_leaves_the_other_s() {
    let two = Two::recorded(runner);
    let pipe = StandIn::called("forward-a", two.dir.path());
    add_resource(&two.leases, A, forward(two.port, &pipe.proc)).expect("record A's forward");
    down_of(&two, A, false, false).expect("A's runner and its forward stop");
    assert!(!two.a.runs() && !pipe.runs());
    assert_eq!(two.rows_of(A), []);
    assert!(two.b.runs());
    assert_eq!(two.rows_of(B), [runner(two.port, &two.b.proc)]);
}

// red when a device with only a forward has every forward on the port stopped
#[test]
fn a_down_by_device_of_a_forward_alone_leaves_the_other_forward_on_the_port() {
    let two = Two::recorded(forward);
    assert_eq!(down_of(&two, A, false, false), Ok(None));
    assert!(!two.a.runs(), "A's forward still runs");
    assert_eq!(two.rows_of(A), []);
    assert!(two.b.runs(), "B's forward was stopped with A's");
    assert_eq!(two.rows_of(B), [forward(two.port, &two.b.proc)]);
}

#[test]
fn a_down_by_device_with_a_supervisor_stops_only_that_device_s() {
    let two = Two::recorded(runner);
    let [for_a, for_b] =
        ["smix-supervise-a", "smix-supervise-b"].map(|name| StandIn::called(name, two.dir.path()));
    for (udid, sidecar) in [(A, &for_a), (B, &for_b)] {
        let row = Resource::Supervisor {
            proc: sidecar.proc.clone(),
        };
        add_resource(&two.leases, udid, row).expect("record the supervisor");
    }
    down_of(&two, A, false, false).expect("A's runner and supervisor stop");
    assert!(!two.a.runs() && !for_a.runs());
    assert!(two.b.runs() && for_b.runs(), "a process of B's was ended");
    assert_eq!(two.rows_of(B).len(), 2);
}

#[test]
fn a_down_by_device_with_take_over_ends_nothing_of_a_device_somebody_drives() {
    let two = Two::recorded(runner);
    let driver = StandIn::called("a-run-on-b", two.dir.path());
    set_holder(&two.leases, B, driver.proc.clone()).expect("somebody drives B");
    down_of(&two, A, false, true).expect("A's runner stops");
    assert!(!two.a.runs());
    assert!(two.b.runs() && driver.runs());
    let kept = read(&two.leases, B).expect("read").expect("B's ledger");
    assert_eq!(kept.holder, driver.proc);
}

#[test]
fn a_down_by_device_with_include_unrecorded_signals_no_session_on_a_shared_port() {
    let two = Two::recorded(runner);
    let signalled = Cell::new(0);
    let mut send = |_: u32, _: &str| {
        signalled.set(signalled.get() + 1);
        Ok(())
    };
    let surveyed = Cell::new(0);
    let survey = |_: u16| {
        surveyed.set(surveyed.get() + 1);
        PortSessions {
            sessions: vec![Session::Pid(two.b.proc.pid)],
            device: Some(B.into()),
            not_asked: Vec::new(),
        }
    };
    let mut probes = PortProbes {
        survey: &survey,
        health_ok: &|_| false,
        read_health: &|_| HealthRead::Refused,
        signal: &mut send,
    };
    down_probing(&two, A, true, false, &mut probes).expect("A's runner stops");
    assert!(!two.a.runs() && two.b.runs());
    assert_eq!((surveyed.get(), signalled.get()), (0, 0));
}

// red when the refusal names no command that gets out of it
#[test]
fn a_port_alone_with_two_live_rows_names_both_and_a_command() {
    let two = Two::recorded(runner);
    let mut send = |pid: u32, _: &str| -> Result<(), String> { panic!("signalled {pid}") };
    let mut probes = PortProbes {
        survey: &|port| panic!("the sessions on port {port} were asked for"),
        health_ok: &|port| panic!("port {port} was asked"),
        read_health: &|port| panic!("port {port} was asked"),
        signal: &mut send,
    };
    let refused = down_impl(
        &two.leases,
        Named::Port(two.port),
        false,
        false,
        None,
        &mut probes,
    );
    let Err(DownError::Refused { why, .. }) = refused else {
        panic!("a port two runners are recorded on was acted on: {refused:?}");
    };
    let (port, a, b) = (two.port, two.a.proc.pid, two.b.proc.pid);
    let said = format!(
        "the ledger has 2 running runners on port {port}: {A} (pid {a}), {B} (pid {b}) — a port \
         is held by one process, so all but one of them is not listening on it, and smix does \
         not pick one. Each is stopped by its device, unless another run holds it, leaving the \
         others: `smix runner down --device {A}`, `smix runner down --device {B}`."
    );
    assert_eq!(why, said);
    assert!(two.a.runs() && two.b.runs());
    assert_eq!(two.rows_of(A).len() + two.rows_of(B).len(), 2);
}

#[test]
fn a_device_whose_rows_left_since_is_refused_and_nothing_is_stopped() {
    let two = Two::recorded(runner);
    let refused = down_of(&two, "TWO-ROWS-GONE", false, false);
    assert_eq!(
        refused,
        Err(DownError::refused(
            Some("TWO-ROWS-GONE"),
            "the ledger no longer records a runner or a port forward for TWO-ROWS-GONE — nothing \
             was stopped. `smix status` shows which runners are up."
        ))
    );
    assert!(two.a.runs() && two.b.runs());
}

#[test]
fn an_unreadable_ledger_of_a_third_device_leaves_the_port_unasked_and_is_not_the_refusal() {
    let two = Two::recorded(runner);
    let broken = |udid: &str| two.leases.path().join(format!("{udid}.json"));
    smix_lease::store::remove(&two.leases, B).expect("B leaves the ledger");
    std::fs::write(broken("TWO-ROWS-C"), "{not json").expect("break a third ledger");
    // the probes panic when the port is asked
    down_of(&two, A, true, false).expect("another device's file refuses nothing");
    assert!(!two.a.runs() && two.b.runs());
    assert_eq!(two.rows_of(A), []);

    std::fs::write(broken(A), "{not json").expect("break A's own");
    let Err(DownError::Refused { device, why }) = down_of(&two, A, false, false) else {
        panic!("a ledger that does not read was acted on");
    };
    assert_eq!(device.as_deref(), Some(A));
    assert!(
        why.contains("TWO-ROWS-A.json") && !why.contains("TWO-ROWS-C"),
        "{why}"
    );
}

/// What a capsule or a bound session asks for, with the real probes: the
/// device's own row, and no other device's when it has none.
#[test]
fn a_bound_device_is_taken_down_by_its_own_row_and_never_by_another_s_port() {
    let two = Two::recorded(runner);
    let ended = down_bound(&two.leases, A, two.port).expect("A's runner stops");
    assert!(!two.a.runs() && two.b.runs());
    let why = ended.port_not_asked().expect("B is on the port");
    assert!(why.contains(&format!("{B}'s runner")), "{why}");
    let pid = two.a.proc.pid;
    assert_eq!(ended.runner.map(|(pid, _)| pid), Some(pid));

    // A again, with no row: the port is B's by now
    let ended = down_bound(&two.leases, A, two.port).expect("there is nothing of A's to stop");
    assert_eq!(ended.runner, None);
    assert_eq!(
        ended.port_not_asked(),
        Some(format!(
            "port {} was not asked — the ledger also records {B}'s runner on it (pid {}), and \
             that one was left as it is; no runner was recorded for {A}, so none was stopped",
            two.port, two.b.proc.pid
        ))
    );
    assert!(two.b.runs());
    assert_eq!(two.rows_of(B).len(), 1);

    let ended = down_bound(&two.leases, B, two.port).expect("B is alone on the port");
    assert_eq!(ended.port_not_asked(), None);
    assert!(!two.b.runs());
}

// red when a device with no row falls back to the rows on its port: a lone
// row is found there without asking whether its process still runs
#[test]
fn a_device_with_no_row_leaves_the_dead_row_of_another_on_the_port() {
    for row in [runner, forward] {
        let mut two = Two::recorded(row);
        smix_lease::store::remove(&two.leases, A).expect("A leaves the ledger");
        two.b.child.kill().expect("B's process ends");
        two.b.child.wait().expect("and is gone");

        let ended = down_bound(&two.leases, A, two.port).expect("there is nothing of A's to stop");
        assert_eq!((ended.runner, ended.port_not_asked()), (None, None));
        assert_eq!(two.rows_of(B), [row(two.port, &two.b.proc)]);
    }
}

#[test]
fn a_device_with_no_row_ends_nothing_while_a_ledger_does_not_read() {
    let two = Two::recorded(runner);
    for gone in [A, B] {
        smix_lease::store::remove(&two.leases, gone).expect("it leaves the ledger");
    }
    std::fs::write(two.leases.path().join("TWO-ROWS-C.json"), "{not json").expect("break a third");
    let Err(DownError::Refused { device, why }) = down_bound(&two.leases, A, two.port) else {
        panic!("a port somebody may be recorded on was asked");
    };
    assert_eq!(device.as_deref(), Some(A));
    assert!(why.contains("TWO-ROWS-C"), "{why}");
}

/// A port asked for `A`, which has no row, while `udid` comes up and is
/// recorded on it; `found` is what the survey finds. Returns the refusal.
fn recorded_during_the_survey(udid: &str, found: bool) -> String {
    let two = Two::recorded(runner);
    for gone in [A, B] {
        smix_lease::store::remove(&two.leases, gone).expect("it leaves the ledger");
    }
    let signalled = Cell::new(0);
    let mut send = |_: u32, _: &str| {
        signalled.set(signalled.get() + 1);
        Ok(())
    };
    let survey = |_: u16| {
        add_resource(&two.leases, udid, runner(two.port, &two.b.proc)).expect("it comes up");
        PortSessions {
            sessions: found
                .then_some(Session::Pid(two.b.proc.pid))
                .into_iter()
                .collect(),
            device: Some(udid.into()),
            not_asked: Vec::new(),
        }
    };
    let mut probes = PortProbes {
        survey: &survey,
        health_ok: &|_| false,
        read_health: &|_| HealthRead::Refused,
        signal: &mut send,
    };
    let ended = down_unrecorded_asking(&two.leases, A, two.port, &mut probes);
    let said = ended
        .expect_err("a recorded runner is not ended here")
        .to_string();
    assert_eq!(signalled.get(), 0, "{said}");
    assert_eq!(two.rows_of(udid).len(), 1, "{said}");
    said
}

// red when a runner recorded while the port was being asked is signalled,
// or when the command says there was none
#[test]
fn a_runner_recorded_during_the_survey_is_not_ended_and_is_named() {
    for udid in [A, B] {
        for found in [true, false] {
            let said = recorded_during_the_survey(udid, found);
            assert!(said.contains(&format!("{udid}'s runner")), "{said}");
        }
    }
}

#[test]
fn a_device_with_no_row_and_a_live_one_on_the_port_is_refused_before_the_port_is_asked() {
    let two = Two::recorded(runner);
    smix_lease::store::remove(&two.leases, A).expect("A leaves the ledger");
    let mut send = |pid: u32, _: &str| -> Result<(), String> { panic!("signalled {pid}") };
    let mut probes = PortProbes {
        survey: &|port| panic!("the sessions on port {port} were asked for"),
        health_ok: &|port| panic!("port {port} was asked"),
        read_health: &|port| panic!("port {port} was asked"),
        signal: &mut send,
    };
    let refused = down_unrecorded_asking(&two.leases, A, two.port, &mut probes);
    assert!(
        matches!(refused, Err(DownError::Refused { .. })),
        "{refused:?}"
    );
    assert!(two.b.runs());
}
