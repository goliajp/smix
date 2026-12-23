//! What each kind of ledger row is: a service, a process, a claim on the
//! device, or only a fact about it. Every match here is exhaustive, so a
//! new kind of row has to be classified before it compiles.

use crate::{Lease, ProcIdentity, Resource};

/// The `kind` of every row this binary could not name, in ledger order.
///
/// A refusal that cannot say WHAT it failed to read is a refusal nobody
/// can act on, so this is what the messages quote.
#[must_use]
pub fn unnamed_kinds(lease: &Lease) -> Vec<String> {
    lease
        .resources
        .iter()
        .filter_map(|r| r.unnamed_kind().map(str::to_string))
        .collect()
}

/// Is this workspace entitled to shut this device down?
///
/// Being in the registry means "smix knows how to address it", not "smix
/// may turn it off". A teardown that shut down every registered device
/// took away sessions nobody here started — someone running a dev server
/// against a registered simulator lost it to a sweep of somebody else's
/// work. The boot row is the record of entitlement, and `None` (no ledger
/// at all) means no.
#[must_use]
pub fn may_shut_down(lease: Option<&Lease>) -> bool {
    lease.is_some_and(|l| {
        // Entitlement is necessary and no longer sufficient. A row this
        // binary cannot read is something open on the device that
        // nothing here can close, and switching the device off would
        // strand it — so having booted it does not settle the question
        // on its own.
        unnamed_kinds(l).is_empty()
            && l.known_resources()
                .any(|r| matches!(r, Resource::Booted { by_us: true }))
    })
}

/// May smix drive this device at all?
///
/// Only a device whose life smix answers for: one it booted, or one a
/// person claimed with a reason. A device that came up any other way —
/// a script spawning the emulator binary, a bare `simctl boot` — was
/// started outside the lifecycle smix keeps, and nothing would shut it
/// down, unlock it or know it is there.
#[must_use]
pub fn may_drive(lease: Option<&Lease>) -> bool {
    lease.is_some_and(|l| l.known_resources().any(answers_for_the_device))
}

/// Whether a row says somebody answers for the device's life. Exhaustive,
/// so a new kind of row is put on one side of this line by whoever adds it.
fn answers_for_the_device(r: &Resource) -> bool {
    match r {
        Resource::Booted { by_us } => *by_us,
        Resource::Claimed { .. } => true,
        Resource::Runner { .. }
        | Resource::AndroidRunner { .. }
        | Resource::PortForward { .. }
        | Resource::Supervisor { .. }
        | Resource::ReversePort { .. }
        | Resource::Emulator { .. }
        | Resource::Environment { .. }
        | Resource::Recording { .. } => false,
    }
}

/// Is this resource a service — a thing that exists to be used by the
/// next command, rather than an activity that excludes it?
///
/// The runner and its plumbing are services: a client driving through
/// them is their purpose. A recording is an activity: two sessions
/// writing over one capture is a collision, not a hand-off. `Booted` is
/// neither a process nor an activity and never blocks adoption.
///
/// Exhaustive on purpose. This was a `matches!` with a default of "not a
/// service", and the `Emulator` row, added later, fell to it without
/// a word: every emulator smix booted then refused the `runner up` → `run`
/// pairing on it. A new kind of row has to be classified here to compile.
pub fn is_service(r: &Resource) -> bool {
    match r {
        Resource::Runner { .. }
        | Resource::AndroidRunner { .. }
        | Resource::PortForward { .. }
        | Resource::Supervisor { .. }
        | Resource::Booted { .. }
        | Resource::Claimed { .. }
        | Resource::ReversePort { .. }
        // Names which AVD this is and where its console went. Like
        // `Booted`, a fact about the device, not something a second
        // session could collide with.
        | Resource::Emulator { .. }
        // Settings to put back, not something a session works through.
        | Resource::Environment { .. } => true,
        Resource::Recording { .. } => false,
    }
}

/// Does this resource stand for a process that can die?
///
/// `Booted` does not: it is a device state, and nothing about it can be
/// probed for liveness. That difference decides whether a ledger without
/// a live holder is an abandoned session or merely a device left on.
pub fn is_process_backed(r: &Resource) -> bool {
    // Exhaustive for the same reason as `is_service`.
    match r {
        Resource::Runner { .. }
        | Resource::Recording { .. }
        | Resource::Supervisor { .. }
        | Resource::AndroidRunner { .. }
        | Resource::PortForward { .. } => true,
        Resource::ReversePort { .. }
        | Resource::Booted { .. }
        | Resource::Claimed { .. }
        | Resource::Emulator { .. }
        | Resource::Environment { .. } => false,
    }
}

/// The row says that smix booted the device, or which emulator that is.
#[must_use]
pub fn of_the_boot(r: &Resource) -> bool {
    match r {
        Resource::Booted { .. } | Resource::Emulator { .. } => true,
        Resource::Runner { .. }
        | Resource::AndroidRunner { .. }
        | Resource::Recording { .. }
        | Resource::Supervisor { .. }
        | Resource::PortForward { .. }
        | Resource::ReversePort { .. }
        | Resource::Claimed { .. }
        | Resource::Environment { .. } => false,
    }
}

/// The row says what a run changed on the device, which stays changed.
#[must_use]
pub fn left_on_the_device(r: &Resource) -> bool {
    match r {
        Resource::Environment { .. } | Resource::ReversePort { .. } => true,
        Resource::Booted { .. }
        | Resource::Emulator { .. }
        | Resource::Runner { .. }
        | Resource::AndroidRunner { .. }
        | Resource::Recording { .. }
        | Resource::Supervisor { .. }
        | Resource::PortForward { .. }
        | Resource::Claimed { .. } => false,
    }
}

/// The process a row names, where it names one.
#[must_use]
pub fn process_of(r: &Resource) -> Option<&ProcIdentity> {
    match r {
        Resource::Runner { proc, .. }
        | Resource::Recording { proc, .. }
        | Resource::Supervisor { proc }
        | Resource::AndroidRunner { proc, .. }
        | Resource::PortForward { proc, .. } => Some(proc),
        Resource::Emulator { proc, .. } => proc.as_ref(),
        Resource::ReversePort { .. }
        | Resource::Booted { .. }
        | Resource::Claimed { .. }
        | Resource::Environment { .. } => None,
    }
}

/// The port of this machine a row holds, where it holds one.
#[must_use]
pub fn served_port(r: &Resource) -> Option<u16> {
    match r {
        Resource::Runner { port, .. } | Resource::AndroidRunner { port, .. } => Some(*port),
        Resource::PortForward { local_port, .. } => Some(*local_port),
        Resource::ReversePort { host_port, .. } => Some(*host_port),
        Resource::Recording { .. }
        | Resource::Supervisor { .. }
        | Resource::Booted { .. }
        | Resource::Claimed { .. }
        | Resource::Emulator { .. }
        | Resource::Environment { .. } => None,
    }
}

/// Why a reconcile leaves a row it finds on a device the next command may
/// take; `None` for a kind that keeps the device from being taken. `Some`
/// for exactly the kinds [`is_service`] names.
#[must_use]
pub fn kept_because(r: &Resource) -> Option<&'static str> {
    match r {
        Resource::Runner { .. } | Resource::AndroidRunner { .. } => {
            Some("a runner left serving, for the next command to adopt")
        }
        Resource::PortForward { .. }
        | Resource::ReversePort { .. }
        | Resource::Supervisor { .. } => Some("serves the runner that was left"),
        Resource::Booted { .. }
        | Resource::Emulator { .. }
        | Resource::Claimed { .. }
        | Resource::Environment { .. } => {
            Some("a record of the device's state, not something to close")
        }
        Resource::Recording { .. } => None,
    }
}

/// Whether `lease` holds anything on its holder's behalf: a process it
/// started, a claim, or a row this binary cannot read. A boot row alone
/// does not; it says who may shut the device down.
#[must_use]
pub fn holds_something(lease: &Lease) -> bool {
    lease.resources.iter().any(|row| {
        row.known()
            .is_none_or(|r| is_process_backed(r) || matches!(r, Resource::Claimed { .. }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32) -> ProcIdentity {
        ProcIdentity {
            pid,
            started_at: "Thu Aug  6 10:00:00 2026".into(),
            cmd: "a stand-in".into(),
        }
    }

    /// One row of each kind; every port and pid is another number.
    fn one_of_each() -> [Resource; 10] {
        let serial = || "emulator-5998".to_string();
        [
            Resource::Runner {
                port: 1,
                proc: proc(11),
                bundle: None,
                log: None,
            },
            Resource::AndroidRunner {
                port: 2,
                serial: serial(),
                proc: proc(12),
                bundle: None,
            },
            Resource::PortForward {
                local_port: 3,
                device_port: 93,
                proc: proc(13),
            },
            Resource::ReversePort {
                device_port: 94,
                host_port: 4,
                serial: serial(),
            },
            Resource::Supervisor { proc: proc(15) },
            Resource::Booted { by_us: true },
            Resource::Claimed {
                at: "2026-08-06T10:00:00Z".into(),
                reason: None,
            },
            Resource::Emulator {
                avd: "an-avd".into(),
                console_log: None,
                proc: Some(proc(18)),
            },
            Resource::Environment {
                changes: Vec::new(),
            },
            Resource::Recording {
                path: "/tmp/a.mp4".into(),
                proc: proc(20),
            },
        ]
    }

    #[test]
    fn only_a_row_that_bars_the_device_has_no_reason_to_be_kept() {
        let rows = one_of_each();
        let kept: Vec<bool> = rows.iter().map(|r| kept_because(r).is_some()).collect();
        let services: Vec<bool> = rows.iter().map(is_service).collect();
        assert_eq!(kept, services);
        assert_eq!(kept.iter().filter(|k| **k).count(), 9);
        assert_eq!(kept_because(&rows[9]), None);
    }

    #[test]
    fn a_row_s_port_is_the_one_on_this_machine() {
        let ports = one_of_each().map(|r| served_port(&r));
        assert_eq!(
            ports,
            [
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                None,
                None,
                None,
                None,
                None,
                None
            ]
        );
    }

    #[test]
    fn a_row_s_process_is_the_one_it_names() {
        let pids = one_of_each().map(|r| process_of(&r).map(|p| p.pid));
        assert_eq!(
            pids,
            [
                Some(11),
                Some(12),
                Some(13),
                None,
                Some(15),
                None,
                None,
                Some(18),
                None,
                Some(20)
            ]
        );
    }
}
