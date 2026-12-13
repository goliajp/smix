use super::*;
use crate::holder_gate::{ios_forward_entries_gate, ios_forwards_on, ios_recorded_on};
use crate::runner_rows::{ForwardEntry, same_runner_lease, stop_forward_rows};
use crate::runner_state::RecordedRunner;
use port::finish_port;
use recorded::stop_recorded_runner;
use smix_adb::wait::Deadline;
use smix_lease::ProcIdentity;
use smix_lease::store;

mod port;
mod recorded;

/// PIDs of `xcodebuild` runner sessions driving the sim that holds
/// `port`, with no state handle of our own to go on.
///
/// This used to be `pkill -f "xcodebuild.*SmixRunner"`, which matches on
/// the process name and so reached every runner on the machine. `smix`
/// supports several at once — `--parallel` and federation both depend on
/// it — and a teardown pinned to one port killed a resident runner on
/// another, belonging to someone else.
///
/// A session that is not answering on this port is not found here, and
/// that is the trade: an unrecorded, wedged runner now has to be stopped
/// by hand rather than by a sweep that could not tell whose it was.
fn unrecorded_sessions_on(port: u16) -> Vec<u32> {
    // Reads the same survey `smix status` reads. It used to run
    // its own `lsof` and its own `pgrep`, which meant two answers to
    // "what counts as a smix runner process" — and two answers drift.
    // The machine root had six copies of its own question and three of
    // them did not consult XDG_DATA_HOME.
    crate::runner_view::listeners()
        .into_iter()
        .filter(|l| l.port == port)
        .filter_map(|l| l.session_pid)
        .collect()
}

/// What to do about runner sessions the device ledger has no record of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unrecorded {
    /// Nothing is holding the port but us.
    None,
    /// Something is, and nobody said to take it down.
    Reported(Vec<u32>),
    /// Something is, and somebody said so.
    Taken(Vec<u32>),
}

/// Decide what a teardown may do to a runner it did not start.
///
/// The ledger is the authority: what is not written down is not this
/// command's to end. `runner up` has said so since C6 — it refuses a
/// port held by a runner the ledger has no record of, rather than killing
/// blindly. `down` did the opposite, quietly, and that is the shape of
/// the 2026-07 incident where a sweep took out another session's runner.
///
/// The fix is not "never" — `up`'s refusal points at `runner down` as the
/// way out, and a guard that leaves someone with no path gets worked
/// around rather than obeyed. It is "not silently": the default reports,
/// and taking it down is something a person says out loud.
#[must_use]
pub fn decide_unrecorded(pids: Vec<u32>, consented: bool) -> Unrecorded {
    if pids.is_empty() {
        Unrecorded::None
    } else if consented {
        Unrecorded::Taken(pids)
    } else {
        Unrecorded::Reported(pids)
    }
}

/// What a teardown says when it will not end a runner it did not start.
///
/// Its own function so the wording can be asserted rather than grepped
/// for: the sentence *is* the deliverable here — a refusal that does not
/// say whose the process might be, or how to proceed, is how a guard
/// turns into an obstacle and then into something people route around.
#[must_use]
pub fn unrecorded_refusal(port: u16, pids: &[u32]) -> String {
    let list = pids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "port {port} is held by a runner the device ledger has no record of \
         (pid {list}), and it is still running.\n\
         It may belong to another session — check before ending it:\n  \
         ps -o lstart=,command= -p {list}\n\
         If it should go, say so:\n  \
         smix runner down --runner-port {port} --include-unrecorded"
    )
}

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
    down_with(port, false, false)
}

/// [`down`], and also end any runner on the port the ledger has no
/// record of. The consent lives in the name: only a person typing
/// `--include-unrecorded` is in a position to know the unrecorded
/// session should go, so only the CLI's flag path calls this.
pub fn down_including_unrecorded(port: u16) -> Result<(), DownError> {
    down_with(port, true, false)
}

/// [`down`], and also end a runner whose device a live process other
/// than this one is driving. Only the CLI's `--take-over` calls it: the
/// person who can see whose run it is decides it should end.
pub fn down_taking_over(port: u16, include_unrecorded: bool) -> Result<(), DownError> {
    down_with(port, include_unrecorded, true)
}

pub(super) fn down_with(port: u16, consent: bool, take_over: bool) -> Result<(), DownError> {
    let leases = machine_leases().map_err(DownError::Refused)?;
    down_impl(&leases, port, consent, take_over, None)
}

/// Tear down the recorded targets on `port`, consulting the caller for
/// each device. A refused device is left in place and the caller reports it.
#[doc(hidden)]
pub fn down_guarded(port: u16, refusal: &dyn Fn(&str) -> Option<String>) -> Result<(), DownError> {
    let leases = machine_leases().map_err(DownError::Refused)?;
    down_impl(&leases, port, false, false, Some(refusal))
}

pub(crate) type TargetRefusal<'a> = dyn Fn(&str) -> Option<String> + 'a;

fn down_impl(
    leases: &smix_lease::store::LeaseDir,
    port: u16,
    consent: bool,
    take_over: bool,
    refusal: Option<&TargetRefusal<'_>>,
) -> Result<(), DownError> {
    let targets = DownTargets {
        leases,
        port,
        take_over,
        refusal,
        refused: std::cell::Cell::new(false),
    };
    let mut problems = Vec::new();
    let mut acted = false;
    if let Some(recorded) = ios_recorded_on(leases, port)? {
        match stop_recorded_runner(&targets, &recorded, &mut problems) {
            Ok(stopped) => acted = stopped,
            Err(DownError::Refused(_)) if targets.refused.get() => {}
            Err(e) if problems.is_empty() => return Err(e),
            Err(e) => problems.push(e.to_string()),
        }
    } else {
        // keep the unguarded call's all-or-nothing holder check
        let entries = if refusal.is_some() {
            ios_forwards_on(leases, port)?
        } else {
            ios_forward_entries_gate(leases, port, take_over)?
        };
        for entry in entries {
            report_forward_stop(targets.stop_forward_entry(&entry), &mut problems);
        }
    }
    if targets.refused.get() {
        return finish_problems(problems);
    }
    finish_port(port, consent, acted, problems)
}

struct DownTargets<'a> {
    leases: &'a smix_lease::store::LeaseDir,
    port: u16,
    take_over: bool,
    refusal: Option<&'a TargetRefusal<'a>>,
    refused: std::cell::Cell<bool>,
}

impl DownTargets<'_> {
    fn scope_refusal(&self, udid: &str) -> Option<String> {
        let why = self.refusal?(udid)?;
        self.refused.set(true);
        Some(why)
    }

    fn authorize_runner(&self, original: &RecordedRunner) -> Result<(), DownError> {
        let udid = &original.state.udid;
        if let Some(why) = self.scope_refusal(udid) {
            return Err(DownError::Refused(why));
        }
        crate::holder_gate::ios_runner_holder(self.leases, self.port, udid, self.take_over)?;
        self.runner_still_recorded(original)
    }

    fn runner_still_recorded(&self, original: &RecordedRunner) -> Result<(), DownError> {
        let udid = &original.state.udid;
        let current = store::read(self.leases, udid)
            .map_err(|e| DownError::Refused(format!("cannot recheck the runner on {udid}: {e}")))?;
        if current.is_some_and(|current| same_runner_lease(&original.lease, &current)) {
            return Ok(());
        }
        Err(DownError::Refused(format!(
            "cannot continue teardown on port {}: the runner, supervisor or lease changed on {udid}",
            self.port
        )))
    }

    fn authorize_forward(&self, udid: &str, port: u16) -> Result<bool, String> {
        if self.scope_refusal(udid).is_some() {
            return Ok(false);
        }
        crate::holder_gate::ios_forward_holder(self.leases, port, udid, self.take_over)?;
        Ok(true)
    }

    fn stop_forward_entry(&self, entry: &ForwardEntry) -> Result<Vec<String>, String> {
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

fn report_forward_stop(result: Result<Vec<String>, String>, problems: &mut Vec<String>) {
    match result {
        Ok(said) => said.iter().for_each(|l| println!("{l}")),
        Err(e) => problems.push(e),
    }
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
    use smix_lease::store::{LeaseDir, add_resource, read, set_holder};
    use smix_lease::{ProcIdentity, Resource};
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
            refused: Cell::new(false),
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
            assert!(
                matches!(
                    targets.authorize_runner(&original),
                    Err(DownError::Refused(_))
                ),
                "the next step accepted the changed {changed}"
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
            !stop_recorded_runner(&targets(&leases, &scope), &original, &mut problems)
                .expect("the original is gone")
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
        down_impl(&leases, port_number, false, false, Some(&authorize))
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
