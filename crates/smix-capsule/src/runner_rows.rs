//! The rows an iOS runner keeps in its device's ledger: the runner, its
//! supervisor and its port forwarder, written as each starts and dropped
//! as each is confirmed stopped.

use crate::runner::build_record;
use crate::runner_state::{RecordedRunner, runner_rows};
use smix_lease::holder::identify_checked;
use smix_lease::store::{self, LeaseDir, proc_row};
use smix_lease::{Lease, ProcIdentity, Resource};

mod forward_stop;
mod on_port;
pub(crate) use forward_stop::stop_forward_rows;
pub use forward_stop::stop_forwards;
pub(crate) use on_port::gives_way;
pub use on_port::{
    Beside, OnPort, OtherRow, RowKind, UnreadLedger, any_live_on_port_except, live_on_port_except,
};

/// Record the port forwarder this process just started, and give back
/// the process the row names.
///
/// An `Err` means the caller stops it: a forwarder nobody recorded is
/// one no `runner down` will find.
pub(crate) fn record_forward_lease(
    leases: &LeaseDir,
    udid: &str,
    port: u16,
    pid: u32,
) -> Result<ProcIdentity, String> {
    let proc = proc_row(pid, identify_checked(pid))?;
    let row = Resource::PortForward {
        local_port: port,
        device_port: port,
        proc: proc.clone(),
    };
    store::add_resource(leases, udid, row).map_err(|e| e.to_string())?;
    Ok(proc)
}

/// Record the supervisor sidecar in the device's ledger.
///
/// The sidecar outlives the command that spawned it and will restart a
/// runner it finds dead. A teardown that does not know about it stops
/// the runner and watches it come back — so the row exists to make the
/// sidecar something a later process can find and stop first. One that
/// cannot be recorded is stopped, and the `Err` says whether it was.
pub(crate) fn record_supervisor_lease(
    leases: &LeaseDir,
    udid: &str,
    pid: u32,
) -> Result<(), String> {
    let Err(e) = add_supervisor(leases, udid, pid) else {
        return Ok(());
    };
    let stopped = match crate::runner::signal(pid, "-TERM") {
        Ok(()) => "it was stopped".to_string(),
        Err(why) => format!("it could not be stopped: {why}"),
    };
    Err(format!(
        "runner supervise: pid {pid} could not be recorded in the device ledger ({e}); {stopped}"
    ))
}

fn add_supervisor(leases: &LeaseDir, udid: &str, pid: u32) -> Result<(), String> {
    let proc = proc_row(pid, identify_checked(pid))?;
    store::add_resource(leases, udid, Resource::Supervisor { proc }).map_err(|e| e.to_string())
}

/// Record this process as the supervisor of the runner it just started on
/// `udid`, in the place of one `holder` had there.
///
/// Starting the runner can have made this process the device's holder, and it
/// goes on running: left there, a `runner down` typed elsewhere would be
/// refused as ending somebody's run. So the holder is put back, after the
/// supervisor is there to be found.
pub(crate) fn record_this_supervisor(
    leases: &LeaseDir,
    udid: &str,
    holder: &ProcIdentity,
) -> Result<(), String> {
    let pid = std::process::id();
    let ends = "so it ends: the runner is up and nothing watches it";
    add_supervisor(leases, udid, pid).map_err(|e| {
        format!(
            "this supervisor (pid {pid}) could not be recorded in the device ledger ({e}), {ends}"
        )
    })?;
    put_back(leases, udid, pid, holder).map_err(|e| {
        format!(
            "this supervisor (pid {pid}) is recorded in the device ledger, but the device's \
             holder before it, pid {}, could not be put back there ({e}), {ends}",
            holder.pid
        )
    })
}

/// Make `holder` the device's holder again where `pid` is it. Judged on the
/// lease that is written: somebody can have taken the device meanwhile.
pub(crate) fn put_back(
    leases: &LeaseDir,
    udid: &str,
    pid: u32,
    holder: &ProcIdentity,
) -> Result<(), store::LeaseError> {
    let Some(mut lease) = store::read(leases, udid)?.filter(|l| l.holder.pid == pid) else {
        return Ok(());
    };
    lease.holder = holder.clone();
    lease.heartbeat_at = store::now_rfc3339();
    store::write(leases, &lease)
}

/// Stop a child this process just started and could not record, and say
/// why in one sentence.
pub(crate) fn abandon(child: &mut std::process::Child, why: &str) -> String {
    match end_started(child) {
        Ok(()) => format!(
            "{why}; pid {} was stopped rather than left unrecorded",
            child.id()
        ),
        Err(e) => format!("{why}; and {e}"),
    }
}

fn end_started(child: &mut std::process::Child) -> Result<(), String> {
    child
        .kill()
        .and_then(|()| child.wait())
        .map(drop)
        .map_err(|e| format!("pid {} could not be stopped: {e}", child.id()))
}

/// Record the runner in the device's lease ledger, and give back the
/// process the row names.
///
/// `smix runner up` returns as soon as the runner is healthy, so the
/// process that wrote this row is gone within seconds while the
/// `xcodebuild` it started keeps the device for hours. The row is what
/// lets the next command tell "someone is working here" from "someone
/// was killed here", and it is what gives that xcodebuild a graceful
/// teardown if nobody ever comes back for it.
///
/// A ledger that cannot be written is not shrugged off: the whole
/// mechanism is the ledger, and a session running without one is exactly
/// the state that leaves crash dialogs behind.
pub(crate) fn record_runner_lease(
    leases: &LeaseDir,
    udid: &str,
    port: u16,
    pid: u32,
    bundle: Option<&str>,
    log: &std::path::Path,
    target: crate::runner::RunnerTarget<'_>,
) -> Result<ProcIdentity, String> {
    let proc = proc_row(pid, identify_checked(pid))?;
    // how a phone's runner was signed, before the row a rebuild starts from:
    // in a file of its own, the ledger's kinds being what every smix here reads
    if let crate::runner::RunnerTarget::Physical {
        team,
        bundle_prefix,
    } = target
    {
        let signed = build_record::Signed {
            team: team.to_string(),
            bundle_prefix: bundle_prefix.map(str::to_string),
        };
        build_record::write_for(leases, udid, &signed, &proc)?;
    }
    let row = Resource::Runner {
        port,
        proc: proc.clone(),
        bundle: bundle.map(str::to_string),
        log: Some(log.display().to_string()),
    };
    if let Err(e) = store::add_resource(leases, udid, row) {
        // the caller ends a runner with no row, and its build goes with it
        return Err(match build_record::forget_for(leases, udid, &proc) {
            Ok(()) => e.to_string(),
            Err(left) => format!("{e}; {}", signing_still_recorded(udid, &left)),
        });
    }
    Ok(proc)
}

/// The port forward `udid`'s ledger records: the host port it listens on
/// and the process the row names, running or not.
pub fn recorded_forward(
    leases: &LeaseDir,
    udid: &str,
) -> Result<Option<(u16, ProcIdentity)>, String> {
    let lease = store::read(leases, udid).map_err(|e| e.to_string())?;
    Ok(match lease.as_ref().and_then(first_forward) {
        Some(Resource::PortForward {
            local_port, proc, ..
        }) => Some((*local_port, proc.clone())),
        _ => None,
    })
}

/// Every device whose ledger records a port forward on host port `port`,
/// with the process its row names.
pub fn forwards_on(leases: &LeaseDir, port: u16) -> Result<Vec<(String, ProcIdentity)>, String> {
    Ok(forward_entries_on(leases, port)?
        .into_iter()
        .filter_map(|entry| match entry.row {
            Resource::PortForward { proc, .. } => Some((entry.udid, proc)),
            _ => None,
        })
        .collect())
}

fn first_forward(lease: &Lease) -> Option<&Resource> {
    lease
        .known_resources()
        .find(|row| matches!(row, Resource::PortForward { .. }))
}

pub(crate) struct ForwardEntry {
    pub udid: String,
    pub lease: Lease,
    pub row: Resource,
}

pub(crate) fn forward_entries_on(
    leases: &LeaseDir,
    port: u16,
) -> Result<Vec<ForwardEntry>, String> {
    let ids = leases
        .device_ids()
        .map_err(|e| format!("list the device ledgers: {e}"))?;
    let mut on = Vec::new();
    for id in ids {
        if let Some(entry) = forward_entry_of(leases, &id)?
            && matches!(&entry.row, Resource::PortForward { local_port, .. } if *local_port == port)
        {
            on.push(entry);
        }
    }
    Ok(on)
}

/// The port forward `udid`'s ledger records, with the ledger it was read in.
pub(crate) fn forward_entry_of(
    leases: &LeaseDir,
    udid: &str,
) -> Result<Option<ForwardEntry>, String> {
    let Some(lease) = store::read(leases, udid).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let Some(row) = first_forward(&lease).cloned() else {
        return Ok(None);
    };
    Ok(Some(ForwardEntry {
        udid: udid.to_string(),
        lease,
        row,
    }))
}

/// Whether two rows name one process. A start time that could not be read is
/// no answer, so a pid alone never says yes.
pub(crate) fn same_process(a: &ProcIdentity, b: &ProcIdentity) -> bool {
    !another_process(a, b) && !a.started_at.is_empty()
}

/// Whether two readings of one device's row name different processes. A start
/// time that was empty in both is the same row, where [`same_process`] has no
/// answer.
pub(crate) fn another_process(a: &ProcIdentity, b: &ProcIdentity) -> bool {
    (a.pid, &a.started_at) != (b.pid, &b.started_at)
}

pub(crate) fn pid_and_start(proc: &ProcIdentity) -> String {
    match proc.started_at.as_str() {
        "" => format!("pid {}, start time not recorded", proc.pid),
        at => format!("pid {}, started {at}", proc.pid),
    }
}

pub(crate) fn same_lease(expected: &Lease, current: &Lease) -> bool {
    current.device_id.eq_ignore_ascii_case(&expected.device_id)
        && current.holder == expected.holder
        && current.acquired_at == expected.acquired_at
}

pub(crate) fn same_runner_lease(expected: &Lease, current: &Lease) -> bool {
    same_lease(expected, current) && runner_rows(expected) == runner_rows(current)
}

/// Drop the runner and supervisor rows once `down` has stopped both, and
/// the whole ledger with them when nothing else is open.
///
/// A ledger failure here is reported, not propagated: teardown already
/// succeeded, and refusing to admit that because the bookkeeping failed
/// would leave callers retrying a stop that already happened.
///
/// # Errors
///
/// The record of how the runner was signed is still there.
pub(crate) fn forget_runner_lease(
    leases: &LeaseDir,
    original: &RecordedRunner,
) -> Result<(), String> {
    let udid = &original.state.udid;
    let processed = runner_rows(&original.lease);
    match store::retain_resources_if(
        leases,
        udid,
        |current| same_runner_lease(&original.lease, current),
        |row| !processed.contains(&Some(row)),
    ) {
        Ok(false) => return Ok(()),
        Ok(true) => {}
        Err(e) => eprintln!("runner down: lease ledger not updated: {e}"),
    }
    build_record::forget_for(leases, udid, &original.proc)
        .map_err(|e| signing_still_recorded(udid, &e))
}

fn signing_still_recorded(udid: &str, why: &str) -> String {
    format!("the record of how the runner on {udid} was signed is still there: {why}")
}

/// Drop the row of `started`, the runner of a bring-up that did not finish,
/// and the record of how it was built. Another runner's row stays, and so
/// does one that cannot be told to be its own. Reported rather than
/// discarded: a stale row makes the next `up` believe a runner is already
/// there. On stderr, because the caller is already returning why the
/// bring-up failed.
pub(crate) fn forget_runner_row(ledger: &LeaseDir, udid: &str, started: &ProcIdentity) {
    if let Err(e) = take_back_runner_row(ledger, udid, started) {
        eprintln!("runner: {e}");
    }
}

/// [`forget_runner_row`], with what is still there handed back.
pub(crate) fn take_back_runner_row(
    ledger: &LeaseDir,
    udid: &str,
    started: &ProcIdentity,
) -> Result<(), String> {
    let own = |row: &Resource| match row {
        Resource::Runner { proc, .. } => same_process(proc, started),
        _ => false,
    };
    let another = std::cell::Cell::new(false);
    let row = match store::retain_resources_if(
        ledger,
        udid,
        |now| {
            let is = |row: &Resource| matches!(row, Resource::Runner { .. });
            another.set(now.known_resources().any(|row| is(row) && !own(row)));
            now.known_resources().any(own)
        },
        |row| !own(row),
    ) {
        // the record can be that runner's, when it names none
        Ok(false) if another.get() => return Ok(()),
        Ok(_) => Ok(()),
        Err(e) => Err(format!(
            "the ledger still holds a runner row for {udid}: {e}"
        )),
    };
    let build = build_record::forget_for(ledger, udid, started)
        .map_err(|e| signing_still_recorded(udid, &e));
    // asked even when the row stayed: the two are separate files
    match (row, build) {
        (Ok(()), build) => build,
        (Err(row), Ok(())) => Err(row),
        (Err(row), Err(build)) => Err(format!("{row}; {build}")),
    }
}
