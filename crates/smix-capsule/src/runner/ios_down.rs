use super::*;
use crate::holder_gate::{ios_forward_entries_gate, ios_forwards_on, ios_recorded_on};
use crate::runner_rows::{ForwardEntry, same_process, same_runner_lease, stop_forward_rows};
use crate::runner_state::{RecordedRunner, runner_rows};
pub(crate) use named::Named;
use named::rows_of;
pub use named::{Stopped, down_bound, down_device, down_unrecorded};
use port::{PortProbes, finish_port};
pub(crate) use recorded::down_recorded_with_stop;
use recorded::stop_recorded_runner;
use smix_adb::wait::Deadline;
use smix_lease::store;
use smix_lease::{ProcIdentity, Resource};

mod named;
mod port;
mod recorded;
mod unrecorded;
pub use unrecorded::{
    Unrecorded, decide_unrecorded, end_unrecorded, unclear_refusal, unrecorded_refusal,
};

/// Tear the runner down. SIGINT first — xcodebuild cancels the XCUITest
/// session cleanly via testmanagerd; a hard kill SIGABRTs the runner app
/// and macOS pops a crash-report dialog that steals user focus.
///
/// If the device's lease records a supervisor pid, cascade a SIGTERM to it
/// BEFORE tearing down xcodebuild. Otherwise the sidecar
/// would flap into a `TEST INTERRUPTED` trigger the moment we send
/// SIGINT to xcodebuild and try to re-cycle a runner we just killed.
/// Stop the runner the device ledger records on `port`. A runner on the
/// port that the ledger has no record of is reported, not ended — it may belong to
/// another session, and [`down_including_unrecorded`] is the sanctioned
/// way through when it should go.
pub fn down(port: u16) -> Result<(), DownError> {
    down_with(Named::Port(port), false, false)
}

/// [`down`], and also end any runner on the port the ledger has no
/// record of. The consent lives in the name: only a person typing
/// `--include-unrecorded` is in a position to know the unrecorded
/// session should go, so only the CLI's flag path calls this.
pub fn down_including_unrecorded(port: u16) -> Result<(), DownError> {
    down_with(Named::Port(port), true, false)
}

/// [`down`], and also end a runner whose device a live process other
/// than this one is driving. Only the CLI's `--take-over` calls it: the
/// person who can see whose run it is decides it should end.
pub fn down_taking_over(port: u16, include_unrecorded: bool) -> Result<(), DownError> {
    down_with(Named::Port(port), include_unrecorded, true)
}

pub(super) fn down_with(named: Named<'_>, consent: bool, take_over: bool) -> Result<(), DownError> {
    let leases = machine_leases().map_err(|why| DownError::refused(None, why))?;
    down_impl(
        &leases,
        named,
        consent,
        take_over,
        None,
        &mut PortProbes::live(&mut signal),
    )
    .map(|_| ())
}

/// The teardown of a cycle: `launcher` as `udid`'s runner, whoever drives the
/// device, or nothing when the ledger names another process by now.
pub(super) fn down_launcher(
    leases: &store::LeaseDir,
    udid: &str,
    launcher: &ProcIdentity,
) -> Result<(), DownError> {
    let named = Named::Launcher { udid, launcher };
    let mut send = signal;
    let mut probes = PortProbes::live(&mut send);
    down_impl(leases, named, false, true, None, &mut probes).map(|_| ())
}

/// Tear down the recorded targets on `port`, consulting the caller for
/// each device. A refused device is left in place and the caller reports it.
#[doc(hidden)]
pub fn down_guarded(port: u16, refusal: &dyn Fn(&str) -> Option<String>) -> Result<(), DownError> {
    down_recorded_with_stop(Named::Port(port), Some(refusal)).map(|_| ())
}

pub(crate) type TargetRefusal<'a> = dyn Fn(&str) -> Option<String> + 'a;

fn down_impl(
    leases: &smix_lease::store::LeaseDir,
    named: Named<'_>,
    consent: bool,
    take_over: bool,
    refusal: Option<&TargetRefusal<'_>>,
    probes: &mut PortProbes<'_>,
) -> Result<Stopped, DownError> {
    let rows = rows_of(leases, named, take_over, refusal.is_some())?;
    let targets = DownTargets {
        leases,
        port: rows.port,
        take_over,
        refusal,
        left_alone: std::cell::RefCell::new(None),
    };
    let mut problems = Vec::new();
    let stopped = if let Some(recorded) = &rows.recorded {
        stop_recorded_runner(&targets, recorded, &mut problems)
            .map(|start| start.map(|start| (recorded.proc.pid, start)))
    } else {
        rows.forwards
            .iter()
            .try_for_each(|entry| {
                report_forward_stop(targets.stop_forward_entry(entry), &mut problems)
            })
            .map(|()| None)
    };
    let stopped = match stopped {
        Ok(stopped) => stopped,
        Err(e) if targets.is_left_alone(&e) => None,
        Err(e @ DownError::Refused { .. }) => return Err(e.after(&problems)),
        Err(e) if problems.is_empty() => return Err(e),
        Err(e) => {
            problems.push(e.to_string());
            None
        }
    };
    // a device the caller left alone ends the port's teardown; it fails only
    // after a problem, and then as a refusal, so nothing goes on past it
    if let Some((device, why)) = targets.left_alone.take() {
        return match problems.is_empty() {
            true => Ok(Stopped::on(rows.port, None)),
            false => Err(DownError::refused(Some(&device), why).after(&problems)),
        };
    }
    let mut ended = Stopped::on(rows.port, stopped);
    ended.beside = named::beside(leases, named, rows.port);
    if let Some(why) = ended.port_not_asked() {
        finish_problems(problems)?;
        println!("runner down: {why}");
        return Ok(ended);
    }
    finish_port(
        rows.port,
        consent,
        rows.recorded.is_some(),
        stopped.is_some(),
        problems,
        probes,
    )?;
    Ok(ended)
}

struct DownTargets<'a> {
    leases: &'a smix_lease::store::LeaseDir,
    port: u16,
    take_over: bool,
    refusal: Option<&'a TargetRefusal<'a>>,
    /// The last device the caller left alone, and why.
    left_alone: std::cell::RefCell<Option<(String, String)>>,
}

impl DownTargets<'_> {
    fn scope_refusal(&self, udid: &str) -> Option<String> {
        let why = self.refusal?(udid)?;
        self.left_alone
            .replace(Some((udid.to_string(), why.clone())));
        Some(why)
    }

    /// Is `e` the caller leaving a device alone, rather than a refusal of
    /// this teardown's own?
    fn is_left_alone(&self, e: &DownError) -> bool {
        match (e, &*self.left_alone.borrow()) {
            (DownError::Refused { device, why }, Some((udid, said))) => {
                device.as_deref() == Some(udid.as_str()) && why == said
            }
            (DownError::Refused { .. } | DownError::Failed(_), _) => false,
        }
    }

    fn authorize_runner(&self, original: &RecordedRunner) -> Result<(), DownError> {
        let udid = &original.state.udid;
        if let Some(why) = self.scope_refusal(udid) {
            return Err(DownError::refused(Some(udid), why));
        }
        crate::holder_gate::ios_runner_holder(self.leases, self.port, udid, self.take_over)?;
        self.runner_still_recorded(original)
    }

    fn runner_still_recorded(&self, original: &RecordedRunner) -> Result<(), DownError> {
        let udid = &original.state.udid;
        let current = store::read(self.leases, udid).map_err(|e| {
            DownError::refused(
                Some(udid),
                format!("cannot recheck the runner on {udid}: {e}"),
            )
        })?;
        if current
            .as_ref()
            .is_some_and(|current| same_runner_lease(&original.lease, current))
        {
            return Ok(());
        }
        if let Some([Some(Resource::Runner { proc, .. }), _]) = current.as_ref().map(runner_rows)
            && !same_process(&original.proc, proc)
        {
            let why = named::replaced(udid, &original.proc, proc);
            return Err(DownError::refused(Some(udid), why));
        }
        Err(DownError::refused(
            Some(udid),
            format!(
                "cannot continue teardown on port {}: the runner, supervisor or lease changed on \
                 {udid}",
                self.port
            ),
        ))
    }

    fn authorize_forward(&self, udid: &str, port: u16) -> Result<bool, DownError> {
        if self.scope_refusal(udid).is_some() {
            return Ok(false);
        }
        crate::holder_gate::ios_forward_holder(self.leases, port, udid, self.take_over)?;
        Ok(true)
    }

    fn stop_forward_entry(&self, entry: &ForwardEntry) -> Result<Vec<String>, DownError> {
        if self.scope_refusal(&entry.udid).is_some() {
            return Ok(Vec::new());
        }
        stop_forward_rows(
            self.leases,
            &entry.udid,
            &entry.lease,
            [&entry.row],
            |port| self.authorize_forward(&entry.udid, port),
        )
    }
}

/// Print what a forward's stop said, or keep its failure; a refusal is
/// handed back, since nothing more may be done against its device.
fn report_forward_stop(
    result: Result<Vec<String>, DownError>,
    problems: &mut Vec<String>,
) -> Result<(), DownError> {
    match result {
        Ok(said) => said.iter().for_each(|l| println!("{l}")),
        Err(DownError::Failed(e)) => problems.push(e),
        Err(refused @ DownError::Refused { .. }) => return Err(refused),
    }
    Ok(())
}

fn stop_supervisor(
    proc: &ProcIdentity,
    authorize: &impl Fn() -> Result<(), DownError>,
    problems: &mut Vec<String>,
) -> Result<(), DownError> {
    problems.extend(stop_supervisor_with(
        proc.pid,
        authorize,
        &|| crate::runner_stop::running_recorded(proc),
        &mut signal,
        || Deadline::after(std::time::Duration::from_secs(5)),
    )?);
    Ok(())
}

fn stop_supervisor_with(
    pid: u32,
    authorize: &impl Fn() -> Result<(), DownError>,
    running: &impl Fn() -> Result<bool, String>,
    signal: &mut impl FnMut(u32, &str) -> Result<(), String>,
    deadline: impl FnOnce() -> Deadline,
) -> Result<Option<String>, DownError> {
    authorize()?;
    if !running()? {
        return Ok(None);
    }
    let term = signal(pid, "-TERM");
    println!("stopping supervisor: pid={pid}");
    if let Err(e) = term {
        eprintln!("supervisor pid {pid}: {e}");
    }
    let deadline = deadline();
    loop {
        let look = deadline.look();
        if !running()? {
            return Ok(None);
        }
        if deadline.passed_by(look) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    authorize()?;
    if !running()? {
        return Ok(None);
    }
    let killed = signal(pid, "-9");
    eprintln!("supervisor pid {pid} ignored SIGTERM for 5s — SIGKILL");
    if let Err(e) = killed
        && running()?
    {
        return Ok(Some(format!(
            "supervisor pid {pid} could not be killed: {e}"
        )));
    }
    Ok(None)
}

fn finish_problems(problems: Vec<String>) -> Result<(), DownError> {
    if problems.is_empty() {
        Ok(())
    } else {
        Err(DownError::Failed(problems.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod refusals;
    mod two_live_rows;
    use smix_lease::store::{LeaseDir, add_resource, read, set_holder};
    use std::cell::Cell;

    const PORT: u16 = 22095;
    const UDID: &str = "IOS-ROW-SWAP";

    fn stand_in(start: &str) -> ProcIdentity {
        ProcIdentity {
            pid: 0,
            started_at: start.into(),
            cmd: "stand-in process".into(),
        }
    }

    fn runner_row(proc: &ProcIdentity) -> Resource {
        Resource::Runner {
            port: PORT,
            proc: proc.clone(),
            bundle: None,
            log: None,
        }
    }

    fn targets<'a>(leases: &'a LeaseDir, refusal: &'a TargetRefusal<'a>) -> DownTargets<'a> {
        DownTargets {
            leases,
            port: PORT,
            take_over: false,
            refusal: Some(refusal),
            left_alone: std::cell::RefCell::new(None),
        }
    }

    #[test]
    fn a_reused_supervisor_pid_never_receives_the_next_signal() {
        for (replace_at, expected_signals) in [(1, &[][..]), (2, &["-TERM"][..])] {
            let checks = Cell::new(0);
            let mut sent = Vec::new();
            let problem = stop_supervisor_with(
                4242,
                &|| {
                    checks.set(checks.get() + 1);
                    Ok(())
                },
                &|| Ok(checks.get() < replace_at),
                &mut |_, signal| {
                    sent.push(signal.to_string());
                    Ok(())
                },
                || Deadline::after(std::time::Duration::ZERO),
            )
            .expect("the supervisor at the recorded identity is gone");
            assert_eq!(checks.get(), replace_at);
            assert_eq!(sent.as_slice(), expected_signals);
            assert_eq!(problem, None);
        }
    }

    #[test]
    fn a_forward_moved_after_port_lookup_is_left_alone() {
        let tmp = tempfile::tempdir().expect("a disposable machine directory");
        let leases = LeaseDir::at(tmp.path().join("leases"));
        let forward = |port| Resource::PortForward {
            local_port: port,
            device_port: port,
            proc: stand_in("same process"),
        };
        let first = forward(PORT);
        add_resource(&leases, UDID, first.clone())
            .expect("write the forward on the requested port");
        let entries = ios_forwards_on(&leases, PORT).expect("resolve the requested port");
        let [entry] = entries.as_slice() else {
            panic!("expected one forward")
        };
        assert_eq!(entry.row, first);

        let replacement = forward(PORT + 1);
        let checks = Cell::new(0);
        let scope = |udid: &str| {
            assert_eq!(udid, UDID);
            checks.set(checks.get() + 1);
            if checks.get() == 1 {
                add_resource(&leases, udid, replacement.clone()).expect("move the forward");
            }
            None
        };
        let stopped = targets(&leases, &scope)
            .stop_forward_entry(entry)
            .expect("a moved row is skipped");
        assert_eq!(checks.get(), 2);
        assert!(
            stopped.is_empty(),
            "the stop path processed a forward: {stopped:?}"
        );
        let lease = read(&leases, UDID)
            .expect("read")
            .expect("the moved forward stays");
        assert_eq!(lease.known_resources().collect::<Vec<_>>(), [&replacement]);
    }

    #[test]
    fn changed_runner_lease_cannot_authorize_another_step() {
        let old = stand_in("original");
        let new = stand_in("replacement");
        let supervisor = Resource::Supervisor { proc: new.clone() };
        for changed in ["runner", "supervisor", "holder", "acquisition"] {
            let tmp = tempfile::tempdir().expect("a disposable machine directory");
            let leases = LeaseDir::at(tmp.path().join("leases"));
            add_resource(&leases, UDID, runner_row(&old)).expect("write the original runner");
            add_resource(&leases, UDID, Resource::Supervisor { proc: old.clone() })
                .expect("write the original supervisor");
            let original = ios_recorded_on(&leases, PORT)
                .expect("read the port")
                .expect("runner");
            assert_eq!(original.proc, old);
            let checks = Cell::new(0);
            let scope = |_: &str| {
                checks.set(checks.get() + 1);
                if checks.get() == 2 {
                    match changed {
                        "runner" => add_resource(&leases, UDID, runner_row(&new)),
                        "supervisor" => add_resource(&leases, UDID, supervisor.clone()),
                        "holder" => set_holder(&leases, UDID, new.clone()),
                        "acquisition" => {
                            let mut lease = read(&leases, UDID).expect("read").expect("lease");
                            lease.acquired_at = "2000-01-01T00:00:00Z".into();
                            store::write(&leases, &lease)
                        }
                        _ => unreachable!(),
                    }
                    .expect("replace part of the original record");
                }
                None
            };
            let targets = targets(&leases, &scope);
            targets
                .authorize_runner(&original)
                .expect("the original can be stopped");
            let Err(DownError::Refused { why, .. }) = targets.authorize_runner(&original) else {
                panic!("the next step accepted the changed {changed}");
            };
            assert_eq!(
                why.contains("by now (pid 0, started replacement)"),
                changed == "runner",
                "{why}"
            );
            assert_eq!(checks.get(), 2);
            let replaced = read(&leases, UDID)
                .expect("read")
                .expect("the changed lease");
            forget_runner_lease(&leases, &original)
                .expect("a teardown with a stale snapshot leaves the updated ledger");
            assert_eq!(read(&leases, UDID).expect("read"), Some(replaced));
        }
    }

    #[test]
    fn runner_teardown_keeps_signing_written_before_its_replacement_row() {
        let tmp = tempfile::tempdir().expect("a disposable machine directory");
        let leases = LeaseDir::at(tmp.path().join("leases"));
        let old = stand_in("original");
        let new = stand_in("replacement");
        let signed = build_record::Signed {
            team: "NEWTEAM".into(),
            bundle_prefix: None,
        };
        add_resource(&leases, UDID, runner_row(&old)).expect("write the original runner");
        let original = ios_recorded_on(&leases, PORT)
            .expect("read the port")
            .expect("runner");
        let checks = Cell::new(0);
        let scope = |udid: &str| {
            checks.set(checks.get() + 1);
            if checks.get() == 2 {
                build_record::write_for(&leases, udid, &signed, &new)
                    .expect("record the new signing");
            }
            None
        };
        let mut problems = Vec::new();
        assert!(
            stop_recorded_runner(&targets(&leases, &scope), &original, &mut problems)
                .expect("the original is gone")
                .is_none()
        );
        assert_eq!(checks.get(), 2);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(read(&leases, UDID).expect("read").is_none());
        let (current, owner) = build_record::read_with_its_runner(&leases, UDID)
            .expect("read signed build")
            .expect("replacement signing remains");
        assert_eq!(current, signed);
        assert!(owner.expect("the replaced build has an owner").is(&new));
    }

    #[test]
    fn a_port_forward_is_rechecked_on_its_device_before_it_is_stopped() {
        let tmp = tempfile::tempdir().expect("a disposable machine directory");
        let leases = LeaseDir::at(tmp.path().join("leases"));
        let port = std::net::TcpListener::bind("127.0.0.1:0").expect("an isolated port");
        let port_number = port.local_addr().expect("listener address").port();
        let gone = ProcIdentity {
            pid: 0,
            started_at: String::new(),
            cmd: "stand-in forward".into(),
        };
        for udid in ["FORWARD-ALLOWED", "FORWARD-PROTECTED"] {
            add_resource(
                &leases,
                udid,
                Resource::PortForward {
                    local_port: port_number,
                    device_port: port_number,
                    proc: gone.clone(),
                },
            )
            .expect("write a forward into the isolated ledger");
            set_holder(&leases, udid, gone.clone()).expect("record the departed holder");
        }

        let checks = Cell::new(0);
        let authorize = |udid: &str| match udid {
            "FORWARD-ALLOWED" => None,
            "FORWARD-PROTECTED" => {
                checks.set(checks.get() + 1);
                (checks.get() >= 2).then(|| "scope acquired after enumeration".into())
            }
            other => panic!("unexpected device {other}"),
        };
        let mut send = |pid: u32, _: &str| -> Result<(), String> { panic!("signalled {pid}") };
        let mut probes = PortProbes {
            survey: &|port| panic!("the sessions on port {port} were asked for"),
            health_ok: &|_| false,
            read_health: &|_| crate::runner::HealthRead::Refused,
            signal: &mut send,
        };
        down_impl(
            &leases,
            Named::Port(port_number),
            false,
            false,
            Some(&authorize),
            &mut probes,
        )
        .expect("one protected forward does not fail the rest of the port teardown");

        assert_eq!(
            checks.get(),
            2,
            "the second authorization saw the new scope"
        );
        let protected = read(&leases, "FORWARD-PROTECTED")
            .expect("read")
            .expect("protected ledger remains");
        assert_eq!(
            protected.known_resources().count(),
            1,
            "the protected forward row stays: {protected:?}"
        );
        assert!(
            read(&leases, "FORWARD-ALLOWED").expect("read").is_none(),
            "the allowed forward was removed"
        );
    }
}
