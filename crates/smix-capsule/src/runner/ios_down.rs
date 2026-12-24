use super::*;
use crate::holder_gate::{ios_forward_entries_gate, ios_forwards_on, ios_recorded_on};
use crate::runner_rows::{ForwardEntry, another_process, same_runner_lease, stop_forward_rows};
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
        // an interrupt has a runner that runs close its session on the phone;
        // a caller that named a port alone has not said whose it is
        if !smix_lease::holder::probe_checked(&original.proc)
            .is_ok_and(|probe| !probe.identity_matches)
        {
            drop(smix_target::registration::Phone::known(udid).map(|phone| phone.guarded()));
            smix_lease::reach::allowed(udid)
                .map_err(|refused| DownError::refused(Some(udid), refused.to_string()))?;
        }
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
            && another_process(&original.proc, proc)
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
mod tests;
