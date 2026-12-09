//! `smix cleanup` asks again, after it closed things, what it asked
//! before: which of the owner's resources could be taken, or which
//! devices and settings were left behind.

use crate::cleanup_cmd::{idle_limit, left_behind, select};
use crate::cmd::host_read_back::{Object, print, rehearsed};
use crate::ledger_walk::{Entry, device_ids, entry};
use crate::outcome::{Verified, changes, fields};
use smix_lease::store::LeaseDir;
use smix_lease::{Lease, owners};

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
        left += select(&lease, &rows, owner, held).take.len();
    }
    Ok(left)
}

/// How many devices a second `--orphans` would still reclaim.
async fn devices_left_behind() -> Result<usize, String> {
    let Some(limit) = idle_limit()? else {
        return Ok(0);
    };
    let leases = smix_capsule::runner::machine_leases()?;
    let running = crate::status_cmd::running_ids().await;
    let now = smix_lease::store::now_rfc3339();
    let mut left = 0;
    for (id, lease) in ledgers(&leases)? {
        let held = smix_lease::holder::probe_checked(&lease.holder);
        if left_behind(&lease, running.contains(&id), held, &now, limit)?.is_some() {
            left += 1;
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
            Verified::No(format!(
                "what is left could not be read after the cleanup: {e}"
            )),
        ),
        Ok(after) => {
            let verified = match left(&after) {
                0 => Verified::Yes,
                n => Verified::No(format!(
                    "{n} thing(s) a second cleanup would still close are left"
                )),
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

/// `smix cleanup` exited 0: survey again and print the result.
pub(super) async fn cleanup(owner: Option<&str>, dry_run: bool, orphans: bool) {
    if dry_run {
        changes::CLEANUP.done(None, rehearsed()).noted().print();
        return;
    }
    let (after, verified) = if orphans {
        let devices = devices_left_behind().await;
        let settings = crate::env_orphans::left_changed().await;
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
    print(changes::CLEANUP.done(None, verified), after);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cleanup_is_read_back_by_what_a_second_one_would_close() {
        let none = fields!({ "owner": "task-a", "left": 0 });
        let (after, verified) = nothing_left(Ok(none.clone()), |a| count(a, &["left"]));
        assert_eq!(verified, Verified::Yes);
        assert_eq!(after, Some(none));

        let some = fields!({ "devices": 1, "settings": 2 });
        let (_, verified) = nothing_left(Ok(some), |a| count(a, &["devices", "settings"]));
        assert_eq!(
            verified,
            Verified::No("3 thing(s) a second cleanup would still close are left".into())
        );

        let (after, verified) =
            nothing_left(Err("UDID-1: its ledger could not be read".into()), |_| 0);
        assert!(after.is_none());
        assert!(matches!(verified, Verified::No(why) if why.contains("UDID-1")));
    }
}
