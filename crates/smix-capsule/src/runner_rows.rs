//! The rows an iOS runner keeps in its device's ledger: the runner, its
//! supervisor and its port forwarder, written as each starts and dropped
//! as each is confirmed stopped.

use smix_lease::store::{self, LeaseDir};
use smix_lease::{ProcIdentity, Resource};

pub(crate) fn record_forward_lease(leases: &LeaseDir, udid: &str, port: u16, pid: u32) {
    let proc = store::identify(pid).unwrap_or(ProcIdentity {
        pid,
        started_at: String::new(),
        cmd: format!("smix runner forward {udid}"),
    });
    if let Err(e) = store::add_resource(
        leases,
        udid,
        Resource::PortForward {
            local_port: port,
            device_port: port,
            proc,
        },
    ) {
        eprintln!("warning: port forward not recorded in the device ledger: {e}");
    }
}

/// Record the supervisor sidecar in the device's ledger.
///
/// The sidecar outlives the command that spawned it and will restart a
/// runner it finds dead. A teardown that does not know about it stops
/// the runner and watches it come back — so the row exists to make the
/// sidecar something a later process can find and stop first.
///
/// Reported rather than propagated: the runner is already up and healthy
/// by this point, and failing the whole bring-up over bookkeeping would
/// throw away a working session.
pub(crate) fn record_supervisor_lease(leases: &LeaseDir, udid: &str, pid: u32) {
    let proc = store::identify(pid).unwrap_or(ProcIdentity {
        pid,
        started_at: String::new(),
        cmd: "smix runner supervise".to_string(),
    });
    if let Err(e) = store::add_resource(leases, udid, Resource::Supervisor { proc }) {
        eprintln!("warning: supervisor not recorded in the device ledger: {e}");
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
) -> Result<(), String> {
    let proc = store::identify(pid).unwrap_or(ProcIdentity {
        pid,
        // An empty start time matches nothing, so a runner that died
        // between spawn and probe reads as gone rather than as a live
        // holder nobody can displace.
        started_at: String::new(),
        cmd: format!("xcodebuild test … id={udid}"),
    });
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
/// Failures here are reported, not propagated: teardown already
/// succeeded, and refusing to admit that because the bookkeeping failed
/// would leave callers retrying a stop that already happened.
pub(crate) fn forget_runner_lease(leases: &LeaseDir, udid: &str) {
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
}
