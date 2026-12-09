use super::*;

/// [`crate::holder::probe_checked`], as a ledger error.
pub(super) fn checked_probe(proc: &ProcIdentity) -> Result<HolderProbe, LeaseError> {
    crate::holder::probe_checked(proc).map_err(|e| LeaseError::Unverifiable {
        pid: proc.pid,
        why: e.0,
    })
}

pub(super) fn held(lease: Lease) -> Result<Held, LeaseError> {
    let holder = checked_probe(&lease.holder)?;
    let mut any_resource_alive = false;
    for row in &lease.resources {
        // Only a runner speaks for "somebody is using this device".
        //
        // A recording is a session's *output*, not the session. Counting
        // it as occupancy sounds harmless and quietly breaks the thing
        // this whole mechanism is for: a session killed mid-recording
        // leaves a `simctl` child still writing, and if that child makes
        // the device read as in-use, nothing will ever send it the SIGINT
        // that writes the mp4 trailer. The file stays unplayable and the
        // ledger row stays forever, waiting for a holder that is dead.
        //
        // A recording nobody is left to stop is exactly an orphan, and
        // orphans are what reconcile is for.
        any_resource_alive |= match row {
            // "I cannot read this row" is not "this row is dead". Answering
            // dead would let a reconcile reclaim a device on the strength
            // of something it could not examine — the shape of an empty
            // predicate, and here it would take a newer smix's session
            // with it.
            Row::Unnamed(_) => true,
            Row::Known(r) => match r {
            // A runner — either platform's — is the session itself.
            Resource::Runner { proc, .. } | Resource::AndroidRunner { proc, .. } => {
                let p = checked_probe(proc)?;
                p.pid_exists && p.identity_matches
            }
            // A supervisor is not a session either: it is the thing that
            // restarts one. A live supervisor with no live runner is a
            // sidecar watching nothing, and treating it as occupancy
            // would keep the device claimed by a session that has ended.
            // A forwarder is a pipe, not a session — same reasoning as
            // a recording. A pipe nobody is talking through does not make
            // a device busy, and counting it as occupancy would leave an
            // abandoned one running forever.
            Resource::Supervisor { .. }
            | Resource::Recording { .. }
            | Resource::PortForward { .. }
            // Neither is a claim: it is a statement about who answers for
            // a device, and nothing about it can be probed for liveness.
            | Resource::Booted { .. }
            | Resource::Claimed { .. }
            // A name, not a process.
            | Resource::Emulator { .. }
            | Resource::RunnerBuild { .. }
            | Resource::Environment { .. }
            // A route is a row in the adb server. There is no process
            // to probe, so it can never make a device look busy — the
            // same answer `PortForward` gets, for a nearer reason.
            | Resource::ReversePort { .. } => false,
            },
        };
    }
    Ok(Held {
        lease,
        holder,
        any_resource_alive,
    })
}
