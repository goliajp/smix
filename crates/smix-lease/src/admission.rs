use super::*;

/// What the world looks like. Gathered by the caller; never read from the
/// world in here.
#[derive(Debug, Clone)]
pub struct Facts {
    /// The ledger on disk with its holder probed, if any.
    pub existing: Option<Held>,
    /// Now, RFC3339.
    pub now: String,
    /// This process's pid — a holder re-entering its own lease is not
    /// contention.
    pub self_pid: u32,
}

/// A close this process owes the device, on behalf of a holder that died.
///
/// Ordered by [`plan_cleanup`], carrying the pid *and* the command line
/// that pid must still be running for the signal to be sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum CleanupAction {
    /// A ledger row this binary has no name for.
    ///
    /// It carries no action because there is none to take: closing
    /// something requires knowing what it is. It is in the plan so that
    /// a teardown cannot report itself complete while a row it could
    /// not read goes unmentioned — a plan that silently drops what it
    /// did not understand reads exactly like a plan that had nothing
    /// left to do.
    #[serde(rename_all = "camelCase")]
    CannotClose {
        /// The `kind` the row gave, verbatim.
        kind: String,
    },
    /// SIGINT the `simctl` child and wait, so the mp4 keeps its trailer.
    #[serde(rename_all = "camelCase")]
    StopRecording {
        /// Where the video was being written.
        path: String,
        /// Must be re-verified at the pid before any signal is sent.
        proc: ProcIdentity,
    },
    /// SIGINT-first teardown of the runner, so testmanagerd ends the
    /// XCUITest session rather than the process dying by SIGABRT.
    #[serde(rename_all = "camelCase")]
    StopRunner {
        /// Runner HTTP port.
        port: u16,
        /// Must be re-verified at the pid before any signal is sent.
        proc: ProcIdentity,
    },
    /// Stop the supervisor sidecar. Emitted before the runner it watches.
    #[serde(rename_all = "camelCase")]
    StopSupervisor {
        /// Must be re-verified at the pid before any signal is sent.
        proc: ProcIdentity,
    },
    /// Stop an Android instrumentation runner.
    #[serde(rename_all = "camelCase")]
    StopAndroidRunner {
        /// Forwarded port.
        port: u16,
        /// Device serial — every host-side call in the teardown names it.
        serial: String,
        /// Must be re-verified at the pid before any signal is sent.
        proc: ProcIdentity,
    },
    /// Stop a port forwarder. Emitted after the runner it serves.
    #[serde(rename_all = "camelCase")]
    StopPortForward {
        /// Port on the host, for the report.
        local_port: u16,
        /// Must be re-verified at the pid before any signal is sent.
        proc: ProcIdentity,
    },
    /// `adb reverse --remove` the route the device was dialling.
    /// Emitted after the runner, like the forward next door.
    #[serde(rename_all = "camelCase")]
    RemoveReversePort {
        /// Device serial — every host-side call in the teardown names it.
        serial: String,
        /// The port on the device, which is what identifies the route.
        device_port: u16,
    },
    /// Put back the settings a run changed and did not restore.
    #[serde(rename_all = "camelCase")]
    RestoreEnvironment {
        /// The device.
        device_id: String,
        /// What to put back, in the order they were changed.
        changes: Vec<environment::EnvChange>,
    },
    /// `simctl shutdown` — only ever emitted for a device this holder
    /// booted.
    #[serde(rename_all = "camelCase")]
    ShutdownSim {
        /// Device to shut down.
        udid: String,
    },
}

/// Why a lease could not be taken, said with the facts the holder needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contention {
    /// The process that took the lease.
    pub holder: ProcIdentity,
    /// When it took the lease (RFC3339).
    pub acquired_at: String,
    /// Whether that process is still running. False means the holder
    /// command finished but what it started is still on the device —
    /// the ordinary state after `smix runner up` returns.
    pub holder_alive: bool,
}

/// The verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// The holder is gone and everything it left running is a service —
    /// a runner, its forwarder, its supervisor. The caller takes over
    /// the lease as-is: resources kept, holder replaced. Tearing this
    /// down would destroy the thing the caller came to use.
    Adoptable,
    /// Nothing holds this device, or this process already does.
    Granted,
    /// Someone else holds it and is alive. Ambiguity is an error, not a
    /// choice: the caller is told who, not made to wait.
    Denied(Contention),
    /// The holder is gone. The lease can be taken *after* these closes
    /// are performed — never before, or the next holder inherits an
    /// orphaned recording and a runner still occupying the device's
    /// automation slot.
    Reclaimable {
        /// Closes owed, in the order they must happen.
        cleanup: Vec<CleanupAction>,
        /// Why the holder was judged gone — carried so the report can
        /// say it rather than assert a bare "stale".
        reason: StaleReason,
    },
}

/// Why a holder was judged gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleReason {
    /// No process at the recorded pid.
    HolderExited,
    /// A process exists at the pid, but it is not the holder — the number
    /// was recycled. Nothing may be signalled at that pid.
    PidRecycled,
    /// The process is there and is the holder, but it stopped beating.
    ///
    /// No longer produced. `assess` returned this until 2026-08-11,
    /// when the ledgers moved from each checkout to the machine and
    /// every tree could act on it. The heartbeat is written when the
    /// ledger is touched, so a holder that takes a device and then
    /// serves for hours is silent by design — `smix-mcp` had held a
    /// simulator for two days with an eighty-three-minute-old heartbeat
    /// while serving — and treating that silence as wedged would have
    /// any `lease reconcile` tear down a live session. Kept as a name so
    /// a ledger or a caller written against it still resolves.
    HeartbeatExpired,
}

/// Something that can perform the closes a plan names.
///
/// The plan says *what* is owed; performing it needs knowledge this crate
/// does not have and should not acquire — how an XCUITest session ends
/// without a crash dialog, what a `simctl` recording needs in order to
/// keep its trailer. Callers that hold that knowledge implement this;
/// callers that only need to gate access take one as an argument.
///
/// The indirection buys one concrete thing beyond tidiness: admission can
/// be tested against a recording double, so "did it clean up before
/// handing the device over" is a question answerable without a device.
pub trait CleanupExecutor {
    /// Perform the closes `device_id`'s ledger owes, in the order given,
    /// and report each. The device says whose rows they are: a port an
    /// action names may be another device's by now.
    fn execute(&self, device_id: &str, actions: &[CleanupAction]) -> Vec<CleanupReport>;
}

/// What became of one owed close, as the gate needs to hear it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupReport {
    /// One line, for the person reading.
    pub line: String,
    /// Did this leave the device in a state the next holder can trust?
    pub clean: bool,
}

/// Judge the facts.
pub fn assess(facts: &Facts) -> Admission {
    let Some(held) = &facts.existing else {
        return Admission::Granted;
    };
    let lease = &held.lease;

    // Re-entering our own lease is not contention. Without this, a
    // holder's second command against its own device would report itself
    // as the obstacle.
    if lease.holder.pid == facts.self_pid {
        return Admission::Granted;
    }

    let reclaim = |reason| Admission::Reclaimable {
        cleanup: plan_cleanup(lease),
        reason,
    };

    let deny = |holder_alive| {
        Admission::Denied(Contention {
            holder: lease.holder.clone(),
            acquired_at: lease.acquired_at.clone(),
            holder_alive,
        })
    };

    let holder_gone = !held.holder.pid_exists || !held.holder.identity_matches;
    if holder_gone {
        // What it started may well outlive it — and what outlives it is
        // usually the point. `smix runner up` exits by design; the
        // runner it leaves behind is a service the next command drives
        // *through*, not a squatter it must wait out. So a dead holder
        // whose surviving resources are all services hands the lease to
        // whoever asks next, resources intact. This used to deny, which
        // barred the quickstart's own `runner up` → `run` pairing on
        // every device — found the first time a full flow ran against a
        // physical phone.
        //
        // A live recording is different: it is an exclusive activity,
        // not a service, and adopting past it would let a second
        // session run over whatever the first was capturing.
        if held.any_resource_alive {
            // A row nobody can read is not a service: "service" is a
            // claim about what the thing is for, and this one has not
            // said. Adopting past it would hand the device to a second
            // session over the top of whatever the first opened.
            if lease
                .resources
                .iter()
                .all(|row| row.known().is_some_and(is_service))
            {
                return Admission::Adoptable;
            }
            return deny(false);
        }
        // A ledger holding nothing but a boot is not an abandoned
        // session — it is a device somebody turned on and has not
        // finished with. `smix sim boot` exits the moment the device is
        // up, so treating its ledger as abandoned would have the very
        // next command shut the device down again, which is what the
        // person just asked for the opposite of. The boot row exists to
        // record who may shut it down later, not to claim the device.
        // Same asymmetry the other way up: an unreadable row counts as
        // something that could still be running, so it withholds the
        // cheap "this device is free" and sends the question down the
        // reclaim path where a person can see it.
        if !lease
            .resources
            .iter()
            .any(|row| row.known().is_none_or(is_process_backed))
        {
            return Admission::Granted;
        }
        return reclaim(if held.holder.pid_exists {
            // A process is there, but it is not the holder — the number
            // was recycled. Nothing may be signalled at that pid.
            StaleReason::PidRecycled
        } else {
            StaleReason::HolderExited
        });
    }

    // The holder itself is alive.
    //
    // A stopped heartbeat used to make it reclaimable, on the reading
    // that a live holder which went quiet is wedged rather than
    // working. Nothing here can tell those apart, and the heartbeat is
    // written when the ledger is touched — so a holder that takes a
    // device and then serves for hours is silent by design. `smix-mcp`
    // is exactly that shape: one had held a simulator since 9 August
    // with a heartbeat eighty-three minutes old, and it was serving.
    //
    // While each tree kept its own ledgers, only that tree could act on
    // the mistake. They are the machine's now, so any `lease reconcile`
    // from any checkout would settle it. Refusing costs a wait;
    // reclaiming costs somebody their session — and the way out of a
    // genuinely wedged holder is to end the process, which a person can
    // establish and this cannot.
    //
    // Unless it holds nothing. A boot row says who may shut the device
    // down, not who is using it — the dead-holder branch reads it that
    // way too — and a long-lived holder that gave the device back keeps
    // only that: an MCP server after smix_release was still named as the
    // device's user for as long as it ran.
    if holds_something(lease) {
        deny(true)
    } else {
        Admission::Granted
    }
}

/// The closes a dead holder's lease owes, in the order they must happen.
///
/// Reverse of the order they were opened: the recording is stopped before
/// the runner that was driving what it recorded, and the device is shut
/// down last, after nothing is left talking to it.
pub fn plan_cleanup(lease: &Lease) -> Vec<CleanupAction> {
    // Reverse-of-opened, with one exception that is not a preference.
    //
    // A supervisor's whole job is to bring a dead runner back. Stop the
    // runner while its supervisor is alive and the teardown undoes
    // itself — so the supervisor goes first regardless of when it was
    // recorded. `runner::down` already cascades in this order; putting
    // it in the plan means a reconcile running hours later, from a
    // different process, does not have to rediscover it.
    let mut plan: Vec<CleanupAction> = lease
        .known_resources()
        .filter_map(|r| match r {
            Resource::Supervisor { proc } => {
                Some(CleanupAction::StopSupervisor { proc: proc.clone() })
            }
            _ => None,
        })
        .collect();
    plan.extend(plan_rest(lease));
    // Forwarders last, for the mirror-image of the supervisor reason:
    // the runner's closing requests still travel through the pipe, and
    // pulling it early turns a clean teardown into a connection error
    // that reads like the runner misbehaved.
    plan.extend(lease.known_resources().filter_map(|r| match r {
        Resource::PortForward {
            local_port, proc, ..
        } => Some(CleanupAction::StopPortForward {
            local_port: *local_port,
            proc: proc.clone(),
        }),
        // Same position, same reason, opposite direction: the app's
        // last requests are still travelling this way out.
        Resource::ReversePort {
            device_port,
            serial,
            ..
        } => Some(CleanupAction::RemoveReversePort {
            serial: serial.clone(),
            device_port: *device_port,
        }),
        _ => None,
    }));
    plan
}

/// Everything except supervisors, reverse-of-opened.
fn plan_rest(lease: &Lease) -> Vec<CleanupAction> {
    lease
        .resources
        .iter()
        .rev()
        .filter_map(|row| {
            // In the plan, in position, carrying no action — because
            // there is none. A teardown that quietly omitted the row it
            // could not read would report itself complete, which is the
            // one thing it must not be able to do here.
            let r = match row {
                Row::Unnamed(_) => {
                    return Some(CleanupAction::CannotClose {
                        kind: row.unnamed_kind().unwrap_or_default().to_string(),
                    });
                }
                Row::Known(r) => r,
            };
            match r {
                // Handled ahead of everything else by `plan_cleanup`.
                Resource::Supervisor { .. } => None,
                // Handled after everything else by `plan_cleanup`.
                Resource::PortForward { .. } | Resource::ReversePort { .. } => None,
                Resource::Recording { path, proc } => Some(CleanupAction::StopRecording {
                    path: path.clone(),
                    proc: proc.clone(),
                }),
                Resource::Runner { port, proc, .. } => Some(CleanupAction::StopRunner {
                    port: *port,
                    proc: proc.clone(),
                }),
                Resource::AndroidRunner {
                    port, serial, proc, ..
                } => Some(CleanupAction::StopAndroidRunner {
                    port: *port,
                    serial: serial.clone(),
                    proc: proc.clone(),
                }),
                // Not ours to shut down. Finding the device already up and
                // then turning it off would take away someone else's session
                // as the price of cleaning up our own.
                Resource::Booted { by_us: false } => None,
                // A claim is the statement that this holder did NOT boot it.
                // Closing it by switching the device off would be the one
                // thing the claim promised not to do.
                Resource::Claimed { .. } => None,
                // Names the device; nothing was opened, so nothing closes.
                Resource::Emulator { .. } => None,
                Resource::Environment { changes } => Some(CleanupAction::RestoreEnvironment {
                    device_id: lease.device_id.clone(),
                    changes: changes.clone(),
                }),
                Resource::Booted { by_us: true } => Some(CleanupAction::ShutdownSim {
                    udid: lease.device_id.clone(),
                }),
            }
        })
        .collect()
}
