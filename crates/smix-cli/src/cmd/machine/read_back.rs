//! `smix cleanup` asks again, after it closed things, what it asked
//! before: which of the owner's resources could be taken, or which
//! devices and settings were left behind.

use crate::cleanup_cmd::guard::{plan_scope_refusal, scope_refusal};
use crate::cleanup_cmd::{idle_limit, left_behind, select};
use crate::cmd::host_read_back::{Object, rehearsed};
use crate::env_orphans::{LeftRow, Restore, restore_verdict};
use crate::ledger_walk::{Entry, device_ids, entry};
use crate::outcome::{Verified, changes, fields};
use crate::running_devices::Running;
use smix_capsule::emulator_process::{NotOurs, may_be_the_recorded};
use smix_error::Cause;
use smix_lease::store::LeaseDir;
use smix_lease::{Lease, Resource, Row, owners};
use smix_runner_wire::ReadValue;

/// Every ledger that is there, or the sentence about the first that
/// could not be read.
fn ledgers(leases: &LeaseDir) -> Result<Vec<(String, Box<Lease>)>, String> {
    let mut read = Vec::new();
    for id in device_ids(leases)? {
        match entry(leases, &id, smix_lease::store::read(leases, &id)) {
            Entry::Lease(lease) => read.push((id, lease)),
            Entry::Absent => {}
            Entry::Unreadable(said) => return Err(said),
        }
    }
    Ok(read)
}

/// How many of `owner`'s resources a second cleanup would still take.
fn owner_s_left(owner: &str) -> Result<usize, String> {
    let leases = smix_capsule::runner::machine_leases()?;
    let mut left = 0;
    for (id, lease) in ledgers(&leases)? {
        let rows = owners::read(&leases, &id)
            .map_err(|e| format!("{id}: whose rows these are could not be read: {e}"))?;
        if !rows.names().contains(&owner) {
            continue;
        }
        let held = smix_lease::holder::probe_checked(&lease.holder);
        let sel = select(&lease, &rows, owner, held);
        if sel.take.is_empty() {
            continue;
        }
        let mine = Lease {
            resources: sel.take.into_iter().map(Row::Known).collect(),
            ..*lease
        };
        if let Some(why) = plan_scope_refusal(&id, &smix_lease::plan_cleanup(&mine)) {
            eprintln!("{id}: left {owner}'s resources — {why}");
        } else {
            left += mine.resources.len();
        }
    }
    Ok(left)
}

/// How many devices a second `--orphans` would still reclaim. Whether a
/// device runs is asked only of one that would be reclaimed if it did.
fn devices_left_behind(running: &Running) -> Result<usize, String> {
    let Some(limit) = idle_limit()? else {
        return Ok(0);
    };
    let leases = smix_capsule::runner::machine_leases()?;
    let now = smix_lease::store::now_rfc3339();
    let mut left = 0;
    for (id, lease) in ledgers(&leases)? {
        let held = smix_lease::holder::probe_checked(&lease.holder);
        let would = left_behind(&lease, true, held, &now, limit);
        if matches!(&would, Ok(Some(_)))
            && let Some(why) = plan_scope_refusal(&id, &smix_lease::plan_cleanup(&lease))
        {
            eprintln!("left {id}: {why}");
            continue;
        }
        let runs = running.if_running(&id, would).map_err(|e| e.to_string())?;
        left += usize::from(runs.is_some());
    }
    Ok(left)
}

/// How many running devices still have settings a second cleanup would
/// put back.
fn settings_left(running: &Running) -> Result<usize, String> {
    let leases = smix_capsule::runner::machine_leases()?;
    let mut left = 0;
    for (id, lease) in ledgers(&leases)? {
        let changed = lease
            .known_resources()
            .any(|r| matches!(r, Resource::Environment { .. }));
        if !changed {
            continue;
        }
        let held = smix_lease::holder::probe_checked(&lease.holder);
        if restore_verdict(held, true) == Restore::PutBack {
            if let Some(why) = scope_refusal(&id, None) {
                eprintln!("left {id}'s settings as they are: {why}");
            } else if running.runs(&id).map_err(|why| why.to_string())? {
                // the settings of an emulator that quit go on no other one
                left += match may_be_the_recorded(&id, &leases) {
                    Ok(()) => 1,
                    Err(NotOurs::Another(_)) => 0,
                    Err(NotOurs::Unread(why)) => return Err(why),
                };
            }
        }
    }
    Ok(left)
}

/// What a count of things still to close says about a cleanup.
fn nothing_left(
    counted: Result<Object, String>,
    left: impl Fn(&Object) -> u64,
) -> (Option<Object>, Verified) {
    match counted {
        Err(e) => (
            None,
            Verified::unread(format!(
                "what is left could not be read after the cleanup: {e}"
            )),
        ),
        Ok(after) => {
            let verified = match left(&after) {
                0 => Verified::read_as_asked(&after),
                n => Verified::differs(
                    Cause::Smix,
                    ReadValue::of(n.into()),
                    format!("{n} thing(s) a second cleanup would still close are left"),
                ),
            };
            (Some(after), verified)
        }
    }
}

fn count(after: &Object, names: &[&str]) -> u64 {
    names
        .iter()
        .filter_map(|name| after.get(*name).and_then(serde_json::Value::as_u64))
        .sum()
}

/// `smix cleanup` exited 0: survey again and print the result. `orphans`
/// is the rows an `--orphans` left unasked, listed in its result even
/// when there are none.
pub(super) async fn cleanup(owner: Option<&str>, dry_run: bool, orphans: Option<&[LeftRow]>) {
    if dry_run {
        let result = changes::CLEANUP.done(None, rehearsed()).noted();
        match orphans {
            Some(left) => result.with(&listing(left)).print(),
            None => result.print(),
        }
        return;
    }
    let (after, verified) = if orphans.is_some() {
        let running = Running::listed().await;
        let devices = devices_left_behind(&running);
        let settings = settings_left(&running);
        let counted = devices.and_then(|devices| {
            settings.map(|settings| fields!({ "devices": devices, "settings": settings }))
        });
        nothing_left(counted, |after| count(after, &["devices", "settings"]))
    } else {
        // without an owner and without --orphans the command exits 2
        let owner = owner.unwrap_or_default();
        let counted = owner_s_left(owner).map(|left| fields!({ "owner": owner, "left": left }));
        nothing_left(counted, |after| count(after, &["left"]))
    };
    let result = changes::CLEANUP
        .done(None, verified)
        .after_read(after.as_ref());
    match orphans {
        Some(left) => result.with(&listing(left)).print(),
        None => result.print(),
    }
}

/// The settings rows kept, as the field a result lists them in.
fn listing(left: &[LeftRow]) -> Object {
    fields!({ "settingsLeft": left })
}

/// `smix cleanup --orphans` exited 1: the result says why, and lists the
/// settings rows kept; `rows` is `None` when the ledgers could not be
/// walked, and the list is then `null`.
pub(super) fn cleanup_failed(cause: Cause, why: String, rows: Option<&[LeftRow]>) {
    changes::CLEANUP
        .done(None, Verified::unread(why.clone()))
        .failed(cause, why)
        .noted()
        .with(&fields!({ "settingsLeft": rows }))
        .print();
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_runner_wire::ReadOutcome;

    #[test]
    fn a_cleanup_is_read_back_by_what_a_second_one_would_close() {
        let none = fields!({ "owner": "task-a", "left": 0 });
        let (after, verified) = nothing_left(Ok(none.clone()), |a| count(a, &["left"]));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(after, Some(none));

        let some = fields!({ "devices": 1, "settings": 2 });
        let (_, verified) = nothing_left(Ok(some), |a| count(a, &["devices", "settings"]));
        assert_eq!(
            verified,
            Verified::differs(
                Cause::Smix,
                ReadValue::of(3.into()),
                "3 thing(s) a second cleanup would still close are left"
            )
        );

        let (after, verified) =
            nothing_left(Err("UDID-1: its ledger could not be read".into()), |_| 0);
        assert!(after.is_none());
        assert!(
            verified.read_outcome() == ReadOutcome::Unread
                && verified.why().is_some_and(|why| why.contains("UDID-1"))
        );
    }

    #[test]
    fn things_still_left_after_a_cleanup_fail_it() {
        let left = crate::outcome::fields!({ "ledgers": 2 });
        let (_, verified) = nothing_left(Ok(left), |_| 2);
        crate::outcome::held::result_fails_on_what_it_read(
            changes::CLEANUP.done(None, verified),
            "cleanup",
        );
    }
}
