//! `smix cleanup --owner <task>`: take down what one task brought up, and
//! nothing else.
//!
//! A task that ends is meant to leave nothing behind, and four tasks each
//! keeping their own list and deleting from it is how one deleted a link
//! another was still using. Here the list is the ledger's: the resources
//! recorded under that owner, closed by the graceful path a reconcile uses,
//! in its order. A device somebody is still working on is left whole and
//! named; what belongs to other owners, or to nobody, stays and is listed.
//! Simulator runtimes and images belong to the machine and are never
//! touched.

use crate::outcome::Failure;
use crate::outcome::failure::say;
use smix_error::{Cause, FailureCode};
use std::process::ExitCode;

use smix_lease::procinfo::ProcUnreadable;
use smix_lease::{CleanupAction, HolderProbe, Lease, Resource, Row, owners};

/// What one device gives up to the cleanup, and what it keeps and why.
#[derive(Debug, PartialEq)]
pub(crate) struct Selection {
    pub take: Vec<Resource>,
    pub keep: Vec<(String, String)>,
    /// The owner's resources were kept because the holder could not be read.
    pub unverified: bool,
}

/// Whether the holder is still running, or why that could not be read.
fn holder_alive(held: Result<HolderProbe, ProcUnreadable>) -> Result<bool, String> {
    held.map(|p| p.pid_exists && p.identity_matches)
        .map_err(|e| e.0)
}

/// Which of `lease`'s resources are `owner`'s to take now. While the
/// device's holder runs, or cannot be read, nothing is taken: closing a
/// runner or the device under a live command pulls it out from under work
/// in progress.
pub(crate) fn select(
    lease: &Lease,
    rows: &owners::Owners,
    owner: &str,
    held: Result<HolderProbe, ProcUnreadable>,
) -> Selection {
    let holder_alive = holder_alive(held);
    let whose = |kind: &str| {
        rows.rows
            .iter()
            .find(|r| r.kind == kind)
            .map(|r| r.owner.as_str())
    };
    let mut take = Vec::new();
    let mut keep = Vec::new();
    for r in lease.known_resources() {
        let kind = owners::kind_of(r);
        match whose(&kind) {
            Some(o) if o == owner => match &holder_alive {
                Ok(false) => take.push(r.clone()),
                Ok(true) => keep.push((
                    kind,
                    format!(
                        "held by pid {} ({}), which is still running",
                        lease.holder.pid,
                        smix_lease::store::redacted(&lease.holder.cmd)
                    ),
                )),
                Err(why) => keep.push((kind, unreadable_holder(lease, why))),
            },
            Some(o) => keep.push((kind, format!("{o}'s"))),
            None => keep.push((kind, "no owner".into())),
        }
    }
    // the caller asks only about a device where the owner has something
    let unverified = holder_alive.is_err();
    Selection {
        take,
        keep,
        unverified,
    }
}

fn unreadable_holder(lease: &Lease, why: &str) -> String {
    let pid = lease.holder.pid;
    format!(
        "whether its holder pid {pid} still runs could not be read ({why}); \
         `ps -o pid,lstart,command -p {pid}` checks it"
    )
}

fn action_kind(a: &CleanupAction) -> &'static str {
    match a {
        CleanupAction::CannotClose { .. } => "unnamed",
        CleanupAction::StopRecording { .. } => "recording",
        CleanupAction::StopRunner { .. } => "runner",
        CleanupAction::StopSupervisor { .. } => "supervisor",
        CleanupAction::StopAndroidRunner { .. } => "androidRunner",
        CleanupAction::StopPortForward { .. } => "portForward",
        CleanupAction::RemoveReversePort { .. } => "reversePort",
        CleanupAction::ShutdownSim { .. } => "booted",
        CleanupAction::RestoreEnvironment { .. } => "environment",
    }
}

/// The close's line, or the party of a close that did not happen with its
/// line.
fn ok(o: &smix_capsule::reconcile::Outcome) -> Result<String, (Option<Cause>, String)> {
    use smix_capsule::reconcile::Outcome;
    match o {
        Outcome::Closed(s) | Outcome::AlreadyGone(s) => Ok(s.clone()),
        // another process of this machine has the recorded pid, or another
        // run holds the device, or whose it is could not be read
        Outcome::Skipped(s) | Outcome::Refused(s) => Err((Some(Cause::Host), s.clone())),
        // a sentence of reconcile's, which holds a signal, a read of the
        // process table, a teardown, adb's or simctl's words alike
        Outcome::Failed(s) => Err((None, s.clone())),
    }
}

/// What a cleanup could not close: how many, and the party of the first
/// (`None` inside when nothing names one); nothing failed while `first`
/// is `None`.
#[derive(Default)]
struct Failures {
    count: usize,
    first: Option<Option<Cause>>,
}

impl Failures {
    fn add(&mut self, party: Option<Cause>) {
        self.count += 1;
        self.first.get_or_insert(party);
    }
}

pub(crate) async fn run(owner: Option<&str>, dry_run: bool) -> ExitCode {
    let Some(owner) = owner else {
        say(
            Cause::Flow,
            "error: cleanup takes down one owner's resources (--owner <task> or SMIX_OWNER), \
             or the devices left behind (--orphans)",
        );
        return ExitCode::from(2);
    };
    let leases = match smix_capsule::runner::machine_leases() {
        Ok(l) => l,
        Err(e) => {
            // the ledger of this machine could not be read
            say(Cause::Host, &format!("error: {e}"));
            return ExitCode::from(1);
        }
    };
    let (mut taken, mut kept, mut failed) = (0, 0, Failures::default());
    let ids = match crate::ledger_walk::device_ids(&leases) {
        Ok(ids) => ids,
        Err(e) => {
            // the ledger of this machine could not be read
            say(Cause::Host, &format!("error: {e}"));
            return ExitCode::from(1);
        }
    };
    for id in ids {
        let read = smix_lease::store::read(&leases, &id);
        let lease = match crate::ledger_walk::entry(&leases, &id, read) {
            crate::ledger_walk::Entry::Lease(lease) => lease,
            crate::ledger_walk::Entry::Absent => continue,
            // a ledger file of this machine's
            crate::ledger_walk::Entry::Unreadable(said) => {
                failed.add(Some(Cause::Host));
                eprintln!("{said}");
                continue;
            }
        };
        let rows = match owners::read(&leases, &id) {
            Ok(rows) => rows,
            // the file of this machine's that says whose the rows are
            Err(e) => {
                failed.add(Some(Cause::Host));
                eprintln!("{id}: whose rows these are could not be read: {e}");
                continue;
            }
        };
        if !rows.names().contains(&owner) {
            continue;
        }
        let held = smix_lease::holder::probe_checked(&lease.holder);
        let sel = select(&lease, &rows, owner, held);
        if sel.unverified {
            // the process table of this machine did not answer for the holder
            failed.add(Some(Cause::Host));
        }
        let mine = Lease {
            resources: sel.take.iter().cloned().map(Row::Known).collect(),
            ..(*lease).clone()
        };
        for action in smix_lease::plan_cleanup(&mine) {
            let kind = action_kind(&action);
            if dry_run {
                println!("{id}: would close {kind}");
                taken += 1;
                continue;
            }
            let outcome = smix_capsule::reconcile::execute(std::slice::from_ref(&action));
            match outcome.first().map(ok) {
                Some(Ok(said)) => {
                    taken += 1;
                    println!("{id}: closed {kind} — {said}");
                    if let Some(sample) = sel.take.iter().find(|r| owners::kind_of(r) == kind)
                        && let Err(e) = smix_lease::store::drop_resource_kind(&leases, &id, sample)
                    {
                        eprintln!("warning: {id}: {kind} closed but still in the ledger: {e}");
                    }
                }
                Some(Err((party, said))) => {
                    failed.add(party);
                    println!("{id}: did not close {kind} — {said}");
                }
                None => {}
            }
        }
        for (kind, why) in &sel.keep {
            kept += 1;
            println!("{id}: left {kind} — {why}");
        }
    }
    let verb = if dry_run { "would close" } else { "closed" };
    let count = failed.count;
    println!("{owner}: {verb} {taken}, left {kept}, failed {count}");
    let Some(party) = failed.first else {
        return ExitCode::SUCCESS;
    };
    let said = format!(
        "{owner}: {count} resource(s) could not be closed; each is said on stderr \
         (what stopped each close is not read into this object)"
    );
    // the first close that did not happen decides, as in every command that
    // fails for several reasons
    match party {
        Some(cause) => Failure::said(cause, FailureCode::DriverError, said),
        None => Failure::unjudged(
            "a type for the close reconcile reports failed, whose sentence holds a signal, \
             a read of the process table, a teardown, adb's or simctl's words alike",
            FailureCode::DriverError,
            said,
        ),
    }
    .print();
    ExitCode::from(1)
}

/// How long a device smix booted may sit with nobody holding it and no
/// command touching it before it counts as left behind:
/// `SMIX_IDLE_DEVICE_SECS`, 30 minutes when unset, `0` for never. A task
/// between two runs holds nothing either, so the time is what tells a
/// pause from a device its task forgot.
pub(crate) fn idle_limit() -> Result<Option<u64>, String> {
    match std::env::var("SMIX_IDLE_DEVICE_SECS") {
        Err(_) => Ok(Some(30 * 60)),
        Ok(v) => match v.parse::<u64>() {
            Ok(0) => Ok(None),
            Ok(n) => Ok(Some(n)),
            Err(_) => Err(format!(
                "SMIX_IDLE_DEVICE_SECS={v:?}: expected a whole number of seconds"
            )),
        },
    }
}

/// Seconds `lease`'s device has sat idle, when it is left behind: running,
/// booted by smix, its holder gone, and untouched for `limit` seconds.
/// `Err` when it would be, but whether its holder is gone could not be read.
pub(crate) fn left_behind(
    lease: &Lease,
    running: bool,
    held: Result<HolderProbe, ProcUnreadable>,
    now: &str,
    limit: u64,
) -> Result<Option<u64>, String> {
    let booted_by_us = lease
        .known_resources()
        .any(|r| matches!(r, Resource::Booted { by_us: true }));
    if !running || !booted_by_us {
        return Ok(None);
    }
    let at = |s: &str| chrono::DateTime::parse_from_rfc3339(s).ok();
    let (Some(now), Some(then)) = (at(now), at(&lease.heartbeat_at)) else {
        return Ok(None);
    };
    let Some(idle) = u64::try_from((now - then).num_seconds())
        .ok()
        .filter(|s| *s >= limit)
    else {
        return Ok(None);
    };
    match holder_alive(held) {
        Ok(true) => Ok(None),
        Ok(false) => Ok(Some(idle)),
        Err(why) => Err(unreadable_holder(lease, &why)),
    }
}

mod reclaim;
pub(crate) use reclaim::{reclaim, reclaim_left_behind};

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::ProcIdentity;
    use smix_lease::owners::{OwnerRow, Owners};

    fn proc_() -> ProcIdentity {
        ProcIdentity {
            pid: 7,
            started_at: "Tue Nov  3 16:00:00 2026".into(),
            cmd: "smix run a.yaml".into(),
        }
    }

    fn lease() -> Lease {
        Lease {
            device_id: "SIM-1".into(),
            holder: proc_(),
            acquired_at: "2026-11-03T07:00:00Z".into(),
            heartbeat_at: "2026-11-03T07:00:00Z".into(),
            resources: vec![
                Row::Known(Resource::Booted { by_us: true }),
                Row::Known(Resource::Runner {
                    port: 22191,
                    proc: proc_(),
                    bundle: None,
                    log: None,
                }),
                Row::Known(Resource::Supervisor { proc: proc_() }),
            ],
        }
    }

    fn live() -> Result<HolderProbe, ProcUnreadable> {
        Ok(HolderProbe {
            pid_exists: true,
            identity_matches: true,
        })
    }

    fn gone() -> Result<HolderProbe, ProcUnreadable> {
        Ok(HolderProbe {
            pid_exists: false,
            identity_matches: false,
        })
    }

    fn unreadable() -> Result<HolderProbe, ProcUnreadable> {
        Err(ProcUnreadable("sysctl kern.proc.pid failed: EPERM".into()))
    }

    fn rows(pairs: &[(&str, &str)]) -> Owners {
        Owners {
            device_id: "SIM-1".into(),
            rows: pairs
                .iter()
                .map(|(k, o)| OwnerRow {
                    kind: (*k).into(),
                    owner: (*o).into(),
                    recorded_at: "t".into(),
                })
                .collect(),
        }
    }

    #[test]
    fn only_the_owners_resources_are_taken_and_the_rest_say_why_not() {
        let sel = select(
            &lease(),
            &rows(&[("booted", "task-a"), ("runner", "task-b")]),
            "task-b",
            gone(),
        );
        assert_eq!(sel.take.len(), 1);
        assert_eq!(owners::kind_of(&sel.take[0]), "runner");
        assert_eq!(
            sel.keep,
            vec![
                ("booted".into(), "task-a's".into()),
                ("supervisor".into(), "no owner".into())
            ]
        );
    }

    #[test]
    fn a_device_still_in_use_gives_up_nothing() {
        let sel = select(
            &lease(),
            &rows(&[("booted", "task-a"), ("runner", "task-a")]),
            "task-a",
            live(),
        );
        assert!(sel.take.is_empty());
        assert!(
            sel.keep
                .iter()
                .any(|(k, why)| k == "runner" && why.contains("still running")),
            "{:?}",
            sel.keep
        );
    }

    #[test]
    fn left_behind_is_running_booted_by_smix_unheld_and_idle_long_enough() {
        let mut l = lease();
        l.heartbeat_at = "2026-11-03T07:00:00+00:00".into();
        let now = "2026-11-03T07:40:00+00:00";
        assert_eq!(left_behind(&l, true, gone(), now, 1800), Ok(Some(2400)));
        assert_eq!(
            left_behind(&l, true, live(), now, 1800),
            Ok(None),
            "somebody holds it"
        );
        assert_eq!(
            left_behind(&l, false, gone(), now, 1800),
            Ok(None),
            "it is off"
        );
        assert_eq!(
            left_behind(&l, true, gone(), now, 3600),
            Ok(None),
            "not idle long enough"
        );
        match left_behind(&l, true, unreadable(), now, 1800) {
            Err(why) => assert!(why.contains("EPERM") && why.contains("pid 7"), "{why}"),
            Ok(idle) => panic!(
                "a device whose holder could not be read was judged {idle:?} instead of a failure"
            ),
        }
        l.resources = vec![Row::Known(Resource::Booted { by_us: false })];
        assert_eq!(
            left_behind(&l, true, gone(), now, 1800),
            Ok(None),
            "smix did not boot it"
        );
    }

    #[test]
    fn an_owner_whose_holder_cannot_be_read_takes_nothing_and_fails() {
        let sel = select(
            &lease(),
            &rows(&[("booted", "task-a"), ("runner", "task-a")]),
            "task-a",
            unreadable(),
        );
        assert!(
            sel.take.is_empty(),
            "resources were taken while the holder could not be read: {:?}",
            sel.take
        );
        assert!(sel.unverified, "kept without counting as a failure");
        assert!(
            sel.keep
                .iter()
                .any(|(k, why)| k == "runner" && why.contains("EPERM") && why.contains("ps -o")),
            "{:?}",
            sel.keep
        );
    }

    #[test]
    fn the_device_goes_last() {
        let sel = select(
            &lease(),
            &rows(&[("booted", "task-a"), ("runner", "task-a")]),
            "task-a",
            gone(),
        );
        let mine = Lease {
            resources: sel.take.into_iter().map(Row::Known).collect(),
            ..lease()
        };
        let kinds: Vec<&str> = smix_lease::plan_cleanup(&mine)
            .iter()
            .map(action_kind)
            .collect();
        assert_eq!(kinds.last(), Some(&"booted"), "{kinds:?}");
        assert!(kinds.contains(&"runner"), "{kinds:?}");
    }
}
