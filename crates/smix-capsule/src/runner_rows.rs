//! The rows an iOS runner keeps in its device's ledger: the runner, its
//! supervisor and its port forwarder, written as each starts and dropped
//! as each is confirmed stopped.

use crate::runner::build_record;
use smix_lease::Resource;
use smix_lease::holder::identify_checked;
use smix_lease::store::{self, LeaseDir, proc_row};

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
) -> Result<smix_lease::ProcIdentity, String> {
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
    let recorded = proc_row(pid, identify_checked(pid)).and_then(|proc| {
        store::add_resource(leases, udid, Resource::Supervisor { proc }).map_err(|e| e.to_string())
    });
    let Err(e) = recorded else {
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

/// Stop a child this process just started and could not record, and say
/// why in one sentence.
pub(crate) fn abandon(child: &mut std::process::Child, why: &str) -> String {
    let pid = child.id();
    match child.kill().and_then(|()| child.wait()) {
        Ok(_) => format!("{why}; pid {pid} was stopped rather than left unrecorded"),
        Err(e) => format!("{why}; and pid {pid} could not be stopped: {e}"),
    }
}

/// Record the runner in the device's lease ledger.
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
) -> Result<(), String> {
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
    store::add_resource(
        leases,
        udid,
        Resource::Runner {
            port,
            proc,
            bundle: bundle.map(str::to_string),
            log: Some(log.display().to_string()),
        },
    )
    .map_err(|e| e.to_string())
}

/// Stop the port forwarder the device's ledger records, and drop its row
/// once it is confirmed stopped.
///
/// The forwarder is its own process on purpose — `up` exits and the pipe
/// must not — which means nothing dies with the runner: the one that
/// outlived a passing e2e by five hours was still forwarding to a phone
/// whose runner was long gone. A ledger that cannot be read, or a
/// forwarder that did not stop, is an `Err` and its row stays, so the
/// next `down` or reconcile finds it.
pub fn stop_forwards(leases: &LeaseDir, udid: &str) -> Result<Vec<String>, String> {
    let lease = store::read(leases, udid)
        .map_err(|e| format!("the port forward on {udid} was left alone: {e}"))?;
    let mut said = Vec::new();
    let mut left = Vec::new();
    for r in lease.iter().flat_map(|l| l.known_resources()) {
        if let Resource::PortForward {
            local_port, proc, ..
        } = r
        {
            said.push(format!(
                "stopping port forward on {local_port}: pid={}",
                proc.pid
            ));
            let outcome = crate::reconcile::stop_port_forward(*local_port, proc);
            if outcome.is_clean() {
                said.push(format!("  {}", outcome.line()));
            } else {
                left.push(outcome.line().to_string());
            }
        }
    }
    if !left.is_empty() {
        return Err(format!(
            "{}; its ledger row is kept so the next `runner down` sees it",
            left.join("; ")
        ));
    }
    store::drop_resource_kind(leases, udid, &forward_sample()).map_err(|e| {
        format!("the port forward on {udid} stopped, but its ledger row was not dropped: {e}")
    })?;
    Ok(said)
}

/// The port forward `udid`'s ledger records: the host port it listens on
/// and the process the row names, running or not.
pub fn recorded_forward(
    leases: &LeaseDir,
    udid: &str,
) -> Result<Option<(u16, smix_lease::ProcIdentity)>, String> {
    let lease = store::read(leases, udid).map_err(|e| e.to_string())?;
    Ok(lease
        .iter()
        .flat_map(|l| l.known_resources())
        .find_map(|r| {
            if let Resource::PortForward {
                local_port, proc, ..
            } = r
            {
                Some((*local_port, proc.clone()))
            } else {
                None
            }
        }))
}

/// Every device whose ledger records a port forward on host port `port`,
/// with the process its row names.
pub fn forwards_on(
    leases: &LeaseDir,
    port: u16,
) -> Result<Vec<(String, smix_lease::ProcIdentity)>, String> {
    let ids = leases
        .device_ids()
        .map_err(|e| format!("list the device ledgers: {e}"))?;
    let mut on = Vec::new();
    for id in ids {
        if let Some((at, proc)) = recorded_forward(leases, &id)?
            && at == port
        {
            on.push((id, proc));
        }
    }
    Ok(on)
}

fn forward_sample() -> Resource {
    Resource::PortForward {
        local_port: 0,
        device_port: 0,
        proc: store::identify_self(),
    }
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
pub(crate) fn forget_runner_lease(leases: &LeaseDir, udid: &str) -> Result<(), String> {
    // Both rows, because `down` stops both: the supervisor first, then
    // the runner. Leaving the supervisor row behind would have the next
    // reconcile try to stop a sidecar that is already gone.
    for sample in [
        Resource::Runner {
            port: 0,
            bundle: None,
            log: None,
            proc: store::identify_self(),
        },
        Resource::Supervisor {
            proc: store::identify_self(),
        },
    ] {
        if let Err(e) = store::drop_resource_kind(leases, udid, &sample) {
            eprintln!("runner down: lease ledger not updated: {e}");
        }
    }
    forget_build(leases, udid)
}

/// The runner is gone, so nothing should still say how it was signed.
fn forget_build(leases: &LeaseDir, udid: &str) -> Result<(), String> {
    build_record::write(leases, udid, None).map_err(|e| {
        format!("the record of how the runner on {udid} was signed is still there: {e}")
    })
}

/// Drop this device's runner row, and the record of how it was built,
/// after a bring-up that did not finish. Reported rather than discarded:
/// a stale row makes the next `up` believe a runner is already there. On
/// stderr, because the caller is already returning why the bring-up failed.
pub(crate) fn forget_runner_row(ledger: &LeaseDir, udid: &str) {
    let runner = Resource::Runner {
        port: 0,
        proc: store::identify_self(),
        bundle: None,
        log: None,
    };
    if let Err(e) = store::drop_resource_kind(ledger, udid, &runner) {
        eprintln!("runner: the ledger still holds a runner row for {udid}: {e}");
    }
    if let Err(e) = forget_build(ledger, udid) {
        eprintln!("runner: {e}");
    }
}
