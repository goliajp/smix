//! `smix cleanup` asks again, after it closed things, what it asked
//! before: which of the owner's resources could be taken, or which
//! devices and settings were left behind.

use crate::cleanup_cmd::{idle_limit, left_behind, select};
use crate::cmd::host_read_back::{Object, rehearsed};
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

/// The devices running now, listed after the cleanup: the simulators
/// simctl calls booted and the emulators adb calls ready, each list kept
/// apart with the reason when it could not be read.
pub(crate) struct Running {
    simulators: Result<Vec<String>, String>,
    emulators: Result<Vec<String>, String>,
}

impl Running {
    async fn listed() -> Self {
        let simulators = smix_simctl::devices::list_blocking()
            .map(|devices| {
                devices
                    .into_iter()
                    .filter(|d| d.state == "Booted")
                    .map(|d| d.udid)
                    .collect()
            })
            .map_err(|e| format!("simctl could not list the simulators: {e}"));
        let emulators = smix_adb::AdbClient::new()
            .devices()
            .await
            .map(|devices| {
                devices
                    .into_iter()
                    .filter(|d| d.state == "device")
                    .map(|d| d.serial)
                    .collect()
            })
            .map_err(|e| format!("adb could not list the emulators: {e}"));
        Self {
            simulators,
            emulators,
        }
    }

    /// Whether `id` is running, from the list its kind of id is in. A
    /// list that could not be read answers for none of its devices.
    pub(crate) fn has(&self, id: &str) -> Result<bool, String> {
        let list = if smix_simctl::registry::is_emulator_serial(id) {
            &self.emulators
        } else {
            &self.simulators
        };
        match list {
            Ok(ids) => Ok(ids.iter().any(|running| running == id)),
            Err(why) => Err(format!("whether {id} is running was not read: {why}")),
        }
    }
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
        match left_behind(&lease, true, held, &now, limit) {
            Ok(None) => {}
            Ok(Some(_)) => left += usize::from(running.has(&id)?),
            Err(why) if running.has(&id)? => return Err(why),
            Err(_) => {}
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
                0 => Verified::read_as_asked(&after),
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
        let running = Running::listed().await;
        let devices = devices_left_behind(&running);
        let settings = crate::env_orphans::left_changed(|id| running.has(id));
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
    changes::CLEANUP
        .done(None, verified)
        .after_read(after.as_ref())
        .print();
}

#[cfg(test)]
mod tests {
    use super::*;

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
            Verified::No("3 thing(s) a second cleanup would still close are left".into())
        );

        let (after, verified) =
            nothing_left(Err("UDID-1: its ledger could not be read".into()), |_| 0);
        assert!(after.is_none());
        assert!(matches!(verified, Verified::No(why) if why.contains("UDID-1")));
    }

    #[test]
    fn a_list_that_was_not_read_answers_for_none_of_its_devices() {
        let running = Running {
            simulators: Err("simctl could not list the simulators: xcrun exited 1".into()),
            emulators: Ok(vec!["emulator-5998".into()]),
        };
        assert_eq!(running.has("emulator-5998"), Ok(true));
        assert_eq!(running.has("emulator-5996"), Ok(false));
        let unread = running
            .has("0F0F0F0F-1111-2222-3333-444444444444")
            .expect_err("simctl's list was not read");
        assert!(
            unread.contains("0F0F0F0F-1111-2222-3333-444444444444")
                && unread.contains("simctl could not list"),
            "{unread}"
        );
    }
}
