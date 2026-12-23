//! Who holds a device, what they opened on it, and how to close it after
//! they die.
//!
//! smix could always tear down what it started, as long as it was the one
//! doing the tearing. Everything else — Ctrl-C on `xcodebuild`, closing
//! Simulator.app, an IDE restart, a CI timeout, another agent's `pkill` —
//! killed the process holding a runner, a recording and a booted simulator,
//! and nothing anywhere remembered that those three things existed. The
//! runner died by SIGKILL rather than the SIGINT that lets testmanagerd
//! end the session cleanly, so macOS put up a crash-report dialog; the
//! recording lost its mp4 trailer; the simulator stayed booted. Teardown
//! then went looking for survivors by matching process command lines,
//! which fails in both directions: it kills another project's runner, and
//! it misses the one whose command line reads differently.
//!
//! A ledger fixes the direction of that question. Instead of "what looks
//! like mine", the next smix command asks "what did the last holder write
//! down", and closes exactly those things by the graceful path the holder
//! never got to take. That is the whole idea: **a kill that had no
//! graceful path gets one at the next startup.**
//!
//! Looking is separated from judging, in the shape [`crate::Facts`] shares
//! with `smix-cli`'s readiness module: the caller probes the world, and
//! everything after that is a pure function. It is what lets the ordering
//! of a teardown be tested without a device.

pub mod beat;
mod classify;
pub use classify::{
    holds_something, is_process_backed, is_service, kept_because, left_on_the_device, may_drive,
    may_shut_down, of_the_boot, process_of, served_port, unnamed_kinds,
};
mod carry;
pub mod environment;
mod guards;
pub mod held;
pub mod holder;
pub mod owners;
pub mod procinfo;
pub mod query;
pub mod reach;
pub mod scope;
pub mod store;
pub mod vanish;
pub use guards::*;
mod admission;
mod resource;
pub use admission::*;
pub use resource::*;

use serde::{Deserialize, Serialize};

/// Enough to recognise a process later, or refuse to signal it.
///
/// A pid alone is not an identity: it outlives the process that owned it
/// and the kernel hands the number to somebody else, so a ledger written
/// an hour ago may point at a stranger. The command line is not an
/// identity either — every concurrent `smix run` has the same one. What
/// does pin it is the pair (pid, start time): the kernel will not reissue
/// a pid to a process that started at the same second, and `ps` reports
/// both. The command line rides along because a person reading a refusal
/// needs to know who holds the device, and a pid does not tell them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcIdentity {
    /// Process id.
    pub pid: u32,
    /// Start time as `ps -o lstart=` reports it. Compared verbatim; it is
    /// an opaque token here, not a date to do arithmetic on.
    pub started_at: String,
    /// Command line, for the human reading a refusal. Written with the
    /// values of `--env` and `--unlock-pin` left out
    /// ([`store::redacted`]): a ledger is a file other processes read.
    #[serde(serialize_with = "store::serialize_redacted")]
    pub cmd: String,
}

/// One device's ledger: a holder, and what it opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lease {
    /// UDID (iOS) or serial (Android).
    pub device_id: String,
    /// The process holding the lease, pinned well enough to recognise.
    pub holder: ProcIdentity,
    /// RFC3339. When the lease was taken.
    pub acquired_at: String,
    /// RFC3339. Last heartbeat.
    pub heartbeat_at: String,
    /// What the holder opened on the device, in the order it opened them.
    pub resources: Vec<Row>,
}

impl Lease {
    /// The rows this binary can name.
    ///
    /// Spelled out at every call site on purpose: a caller that means
    /// "all of them" and a caller that means "the ones I understand"
    /// were the same expression before, and that is how a teardown came
    /// to look complete while skipping what it could not read.
    pub fn known_resources(&self) -> impl Iterator<Item = &Resource> {
        self.resources.iter().filter_map(Row::known)
    }
}

pub use holder::HolderProbe;

/// A ledger found on disk, together with what its holder's pid looks like
/// right now.
///
/// The two travel as one because a lease without a probe is not a state
/// the caller may be in: it would leave `assess` to decide what an
/// unprobed holder means, and the only answers available there are a
/// guess.
#[derive(Debug, Clone)]
pub struct Held {
    /// The ledger.
    pub lease: Lease,
    /// What the caller found at the holder's pid.
    pub holder: HolderProbe,
    /// Whether any process the ledger records is still running.
    ///
    /// The holder is usually a short-lived command: `smix runner up`
    /// spawns an `xcodebuild` in its own process group and exits, so the
    /// holder is gone within seconds while the runner it started keeps
    /// the device occupied for hours. Judging occupancy by the holder
    /// alone would let the next command treat that live runner as an
    /// orphan and tear it down — the mechanism meant to protect sessions
    /// killing the healthiest one on the machine.
    pub any_resource_alive: bool,
}

/// Whether a ledger still describes anything, and the sentence for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PruneVerdict {
    /// Keep it, for the stated reason.
    Keep(&'static str),
    /// Nothing here describes the machine any more.
    Remove,
}

/// Does this ledger still describe something?
///
/// Pure, and fed `device_is_on` rather than asking, for the reason
/// `is_running` is pure: judging and doing I/O in the same breath makes a
/// rule testable only against whatever this machine happens to be doing.
///
/// `device_is_on` is `None` when the machine cannot tell — an Android
/// serial and a physical iPhone are not in `simctl`'s list at all.
/// Not-listed must never collapse into off: that would delete the record
/// of a device whose state nobody here can see.
///
/// The boot row is the reason this exists. `any_resource_alive` reads
/// `Booted` as false by construction, which is correct for what that
/// field means — a boot is not a process and cannot be probed — and
/// wrong as the last word on whether a ledger is empty. A device that is
/// on, with a row saying smix turned it on, is a ledger holding the only
/// answer to a question `smix status` is asked and `pick-dev-sim` acts
/// on.
pub fn prune_verdict(held: &Held, device_is_on: Option<bool>) -> PruneVerdict {
    if held.holder.pid_exists && held.holder.identity_matches {
        return PruneVerdict::Keep("held by a live holder");
    }
    if held.any_resource_alive {
        return PruneVerdict::Keep("holder gone but something it started is still running");
    }
    let booted_by_us = held
        .lease
        .known_resources()
        .any(|r| matches!(r, Resource::Booted { by_us: true }));
    if booted_by_us {
        return match device_is_on {
            Some(true) => PruneVerdict::Keep(
                "still switched on and this ledger is the only record of who turned it on",
            ),
            None => PruneVerdict::Keep(
                "says smix booted it and this machine cannot tell whether it is still on",
            ),
            Some(false) => PruneVerdict::Remove,
        };
    }
    // A claim is kept on exactly the same terms as a boot row, and for
    // the same reason: while the device is on, this ledger is the only
    // record that anybody answered for it. The terms matter more here
    // than for a boot, because a claim that outlived its device would be
    // an escape hatch nobody checks the far side of — the device going
    // off is what ends it, with `lease release` for ending it sooner.
    let claimed = held
        .lease
        .known_resources()
        .any(|r| matches!(r, Resource::Claimed { .. }));
    if claimed {
        return match device_is_on {
            Some(true) => PruneVerdict::Keep(
                "still switched on and this ledger is the only record of who answered for it",
            ),
            None => {
                PruneVerdict::Keep("claimed, and this machine cannot tell whether it is still on")
            }
            Some(false) => PruneVerdict::Remove,
        };
    }
    PruneVerdict::Remove
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod boot_only_tests;

#[cfg(test)]
mod ordering_tests;

#[cfg(test)]
mod entitlement_tests;

#[cfg(test)]
mod destructive_gate_tests;

#[cfg(test)]
mod forward_ordering_tests;
