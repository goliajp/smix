//! `runner up` on a port the ledgers record another device on.
//!
//! It asked the port and nothing else, so a runner that was recorded but
//! did not answer at that moment let a second one start on the same port,
//! and from then on the port could speak for neither of them.

use super::standins::{
    CASE, RECORDS_AND_LISTS, Started, WAITS, a_port_answering_now, a_port_answering_once,
    bring_up_in, ended, executable, gone_within, listing, pids_in, rows, running,
};
use smix_capsule::runner::{
    Attempt, AttemptError, BringUpAttempter, BringUpForwardingThrough, RealBringUp, RunnerTarget,
    UpError, UpOptions, machine_leases, up_on_with,
};
use smix_capsule::runner_rows::RowKind;
use smix_lease::store::{LeaseDir, add_resource};
use smix_lease::{ProcIdentity, Resource};
use std::path::Path;
use std::time::Duration;

const ASKED: &str = "00000000-0000-4000-8000-0000000007A1";
const OTHER: &str = "00000000-0000-4000-8000-0000000007A2";
const PHONE: &str = "00008999-000A11C0FFEE007A";
const REACHED: &str = "the attempt was made";

type AnAttempt<'a> = dyn FnMut(&LeaseDir, u16) + 'a;

/// What happens between the first look at the port and the bring-up.
struct Between<'a, A: BringUpAttempter>(Box<AnAttempt<'a>>, A);

impl<A: BringUpAttempter> BringUpAttempter for Between<'_, A> {
    fn attempt(
        &mut self,
        ledger: &LeaseDir,
        root: &Path,
        udid: &str,
        port: u16,
        bundle: Option<&str>,
        runner_project: Option<&Path>,
        target: RunnerTarget<'_>,
        record_enabled: bool,
        supervise: bool,
        attach: bool,
        timeout_secs: u64,
    ) -> Result<Attempt, AttemptError> {
        (self.0)(ledger, port);
        self.1.attempt(
            ledger,
            root,
            udid,
            port,
            bundle,
            runner_project,
            target,
            record_enabled,
            supervise,
            attach,
            timeout_secs,
        )
    }
}

/// An attempt that only says it was made.
struct Reached;

impl BringUpAttempter for Reached {
    fn attempt(
        &mut self,
        _: &LeaseDir,
        _: &Path,
        _: &str,
        _: u16,
        _: Option<&str>,
        _: Option<&Path>,
        _: RunnerTarget<'_>,
        _: bool,
        _: bool,
        _: bool,
        _: u64,
    ) -> Result<Attempt, AttemptError> {
        Err(AttemptError::Stop(REACHED.into()))
    }
}

fn this_process() -> ProcIdentity {
    smix_lease::store::identify_self()
}

fn runner(port: u16, proc: ProcIdentity) -> Resource {
    Resource::Runner {
        port,
        proc,
        bundle: None,
        log: None,
    }
}

fn forward(port: u16, proc: ProcIdentity) -> Resource {
    Resource::PortForward {
        local_port: port,
        device_port: port,
        proc,
    }
}

/// `runner up` for [`ASKED`] on `port`, with an attempt that only says so.
fn up(root: &Path, port: u16) -> UpError {
    up_on_with(
        &mut Reached,
        &LeaseDir::at(root.join("leases")),
        root,
        ASKED,
        port,
        Some("dev.fixture"),
        None,
        UpOptions::default(),
        RunnerTarget::Simulator,
    )
    .expect_err("no attempt here brings a runner up")
}

// red when `runner up` asks only the port
#[test]
fn another_device_s_running_row_refuses_the_port_before_anything_starts() {
    for (device, what, row) in [
        (OTHER, RowKind::Runner, runner as fn(_, _) -> _),
        (PHONE, RowKind::PortForward, forward),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let leases = LeaseDir::at(dir.path().join("leases"));
        let port = a_port_answering_now(false);
        let me = this_process();
        add_resource(&leases, device, row(port, me.clone())).expect("record it");
        let said = up(dir.path(), port);
        assert_eq!(
            said.to_string(),
            format!(
                "port {port} is recorded for {device}'s {what} (pid {}), which is still \
                 running, so a runner for {ASKED} was not started there — no runner was built or \
                 started. Bring this one up on another port with --runner-port, or stop the \
                 other first with `smix runner down --device {device}` (refused while another \
                 run holds {device}).",
                me.pid
            )
        );
        assert!(
            matches!(&said, UpError::PortRecordedForAnother { port: p, device: d, what: w, pid, .. }
                if (*p, d.as_str(), *w, *pid) == (port, device, what, me.pid)),
            "{said:?}"
        );
    }
}

/// The device asked for keeps a runner it has on a port of its own, and is
/// told so.
#[test]
fn a_refused_port_names_the_runner_the_device_already_has() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path().join("leases"));
    let (port, own) = (a_port_answering_now(false), a_port_answering_now(false));
    add_resource(&leases, OTHER, runner(port, this_process())).expect("record the other");
    add_resource(&leases, ASKED, runner(own, this_process())).expect("record its own");
    let said = up(dir.path(), port).to_string();
    assert!(
        said.ends_with(&format!(" {ASKED}'s own runner was left as it is.")),
        "{said}"
    );
}

#[test]
fn a_row_whose_process_ended_or_on_another_port_stops_no_bring_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path().join("leases"));
    let port = a_port_answering_now(false);
    add_resource(&leases, OTHER, runner(port, ended())).expect("record the ended one");
    add_resource(
        &leases,
        PHONE,
        forward(a_port_answering_now(false), this_process()),
    )
    .expect("record a forward");
    let said = up(dir.path(), port).to_string();
    assert!(said.contains(REACHED), "{said}");
}

/// A checkout to bring a runner up from, with stand-ins on its path.
fn a_checkout() -> (tempfile::TempDir, Started) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::create_dir(root.join("Runner.xcodeproj")).expect("a project to name");
    executable(&root.join("forwarder"), WAITS);
    executable(&root.join("xcodebuild"), WAITS);
    executable(&root.join("xcrun"), RECORDS_AND_LISTS);
    std::fs::write(root.join("xcrun.lists"), listing(ASKED)).expect("the listing");
    let started = Started {
        pid_files: vec![root.join("forwarder.pids"), root.join("xcodebuild.pids")],
        children: Vec::new(),
    };
    (dir, started)
}

/// In the process of its own: a bring-up of `udid` that finds the port free
/// and another device recorded on it once its own process is.
fn overtaken(udid: &str, port: u16, real: impl BringUpAttempter, target: RunnerTarget<'_>) {
    let root = std::env::current_dir().expect("cwd");
    let other: ProcIdentity =
        serde_json::from_slice(&std::fs::read(root.join("other.json")).expect("the other"))
            .expect("a process identity");
    println!("port={port}");
    let write = move |leases: &LeaseDir, port: u16| {
        add_resource(leases, OTHER, runner(port, other.clone())).expect("the other comes first");
    };
    let result = up_on_with(
        &mut Between(Box::new(write), real),
        &machine_leases().expect("a machine directory"),
        &root,
        udid,
        port,
        Some("dev.fixture"),
        Some(&root.join("Runner.xcodeproj")),
        UpOptions::default(),
        target,
    );
    println!(
        "bring-up ended: {}",
        result.expect_err("no runner comes up")
    );
}

/// Drive the case `name` and hold what it left to what it says: `udid`'s
/// `what` is stopped, and the other device's row and process stay.
fn gives_way(name: &str, udid: &str, what: &str, program: &str) {
    let (dir, _started) = a_checkout();
    let root = dir.path();
    let other = this_process();
    std::fs::write(
        root.join("other.json"),
        serde_json::to_vec(&other).expect("json"),
    )
    .expect("name the other");
    let name = format!("a_port_recorded_for_another_device::{name}");
    let said = bring_up_in(
        root,
        &name,
        "overtaken",
        &[("SMIX_RUNNER_UP_TIMEOUT_SECS", "2")],
    );
    let port = said
        .lines()
        .find_map(|l| l.split_once("port=").map(|(_, p)| p.to_string()))
        .expect("the port");
    // a process stopped as soon as it is recorded may not have written its pid
    for pid in pids_in(&root.join(format!("{program}.pids"))) {
        assert!(gone_within(pid, Duration::from_secs(10)), "{pid}:\n{said}");
    }
    assert!(running(other.pid), "{said}");
    assert_eq!(rows(root, udid, |_| true), 0, "{said}");
    assert_eq!(rows(root, OTHER, |_| true), 1, "{said}");
    for part in [
        format!(
            "port {port} was recorded for {OTHER}'s runner (pid {}) while a {what} for {udid} \
             was starting there. The one for {udid} (pid ",
            other.pid
        ),
        ") was stopped again and its row taken back. Bring this one up on another port".into(),
    ] {
        assert!(said.contains(&part), "{part}\n{said}");
    }
    assert!(!said.contains("no runner was built or started"), "{said}");
}

// red when the port is looked at only before the bring-up
#[test]
fn a_runner_recorded_while_this_one_was_starting_keeps_the_port() {
    if std::env::var(CASE).is_ok() {
        return overtaken(
            ASKED,
            a_port_answering_now(false),
            RealBringUp,
            RunnerTarget::Simulator,
        );
    }
    gives_way(
        "a_runner_recorded_while_this_one_was_starting_keeps_the_port",
        ASKED,
        "runner",
        "xcodebuild",
    );
}

#[test]
fn a_runner_recorded_while_a_phone_s_forward_was_starting_keeps_the_port() {
    if std::env::var(CASE).is_ok() {
        let root = std::env::current_dir().expect("cwd");
        let forwarder = root.join("forwarder");
        let port = a_port_answering_once(root.join("forwarder.pids"));
        let target = RunnerTarget::Physical {
            team: "TEAM000000",
            bundle_prefix: None,
        };
        return overtaken(PHONE, port, BringUpForwardingThrough(&forwarder), target);
    }
    gives_way(
        "a_runner_recorded_while_a_phone_s_forward_was_starting_keeps_the_port",
        PHONE,
        "port forward",
        "forwarder",
    );
}

/// One damaged ledger of an unrelated device does not stop every bring-up
/// of the machine; it is said and passed.
#[test]
fn a_ledger_that_does_not_read_is_named_and_the_bring_up_goes_on() {
    if std::env::var(CASE).is_ok() {
        let root = std::env::current_dir().expect("cwd");
        let port = a_port_answering_now(false);
        println!("port={port}");
        println!("bring-up ended: {}", up(&root, port));
        return;
    }
    let (dir, _started) = a_checkout();
    let leases = LeaseDir::at(dir.path().join("leases"));
    add_resource(&leases, OTHER, runner(a_port_answering_now(false), ended()))
        .expect("a ledger to damage");
    std::fs::write(
        dir.path().join("leases").join(format!("{OTHER}.json")),
        "{not a ledger",
    )
    .expect("damage it");
    let said = bring_up_in(
        dir.path(),
        "a_port_recorded_for_another_device::a_ledger_that_does_not_read_is_named_and_the_bring_up_goes_on",
        "unread",
        &[],
    );
    assert!(
        said.contains(&format!(
            "runner up: the ledger of {OTHER} could not be read ("
        )) && said.contains("so whether it records a runner on port "),
        "{said}"
    );
    assert!(said.contains(REACHED), "{said}");
}
