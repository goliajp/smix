//! A lease command reads the ledger again after it wrote it, and says
//! whether what is there now is what it was asked for.

use super::*;
use crate::cmd::host_read_back::{Object, device, rehearsed};
use crate::outcome::{Verified, changes, fields};
use smix_error::Cause;
use smix_lease::Resource;
use smix_runner_wire::ReadValue;

/// The reason of the claim on `udid`'s ledger: `None` with no claim,
/// `Some(None)` for one written without a reason.
fn claim_on(leases: &LeaseDir, udid: &str) -> Result<Option<Option<String>>, String> {
    let lease = store::read(leases, udid).map_err(|e| e.to_string())?;
    Ok(lease.and_then(|l| {
        l.known_resources().find_map(|r| {
            if let Resource::Claimed { reason, .. } = r {
                Some(reason.clone())
            } else {
                None
            }
        })
    }))
}

/// What the claim read from a ledger says: against the reason a claim
/// was made with, or against a release when `asked` is `None`.
pub(super) fn claim(
    asked: Option<&str>,
    read: Result<Option<Option<String>>, String>,
) -> (Option<Object>, Verified) {
    let found = match read {
        Ok(found) => found,
        Err(e) => {
            return (
                None,
                Verified::unread(format!("the ledger could not be read afterwards: {e}")),
            );
        }
    };
    let after = match &found {
        Some(reason) => fields!({ "claimed": true, "reason": reason }),
        None => fields!({ "claimed": false }),
    };
    let verified = match (asked, &found) {
        (Some(_), None) => Verified::differs(
            Cause::Smix,
            ReadValue::of(false.into()),
            "the ledger holds no claim after one was written",
        ),
        (Some(asked), Some(reason)) if reason.as_deref() != Some(asked) => Verified::differs(
            Cause::Smix,
            ReadValue::of(serde_json::json!({"reason": reason})),
            match reason {
                Some(reason) => format!(
                    "the ledger's claim gives the reason \"{reason}\", not the one asked for"
                ),
                None => "the ledger's claim gives no reason, not the one asked for".into(),
            },
        ),
        (Some(_), Some(_)) | (None, None) => Verified::read_as_asked(&found),
        (None, Some(_)) => Verified::differs(
            Cause::Smix,
            ReadValue::of(true.into()),
            "the ledger still holds a claim after the release",
        ),
    };
    (Some(after), verified)
}

/// `lease claim` wrote a claim with `reason`.
pub(super) fn claimed(leases: &LeaseDir, udid: &str, reason: &str) {
    let (after, verified) = claim(Some(reason), claim_on(leases, udid));
    changes::LEASE_CLAIM
        .done(device(udid), verified)
        .after_read(after.as_ref())
        .print();
}

/// `lease claim` wrote nothing: smix booted the device.
pub(super) fn claim_not_needed(udid: &str) {
    let why = "smix booted this device, so it is answered for already and no claim was written";
    changes::LEASE_CLAIM
        .done(device(udid), Verified::unread(why))
        .noted()
        .print();
}

/// `lease release --device` gave the claim up, or found none.
pub(super) fn released(leases: &LeaseDir, udid: &str) {
    let (after, verified) = claim(None, claim_on(leases, udid));
    changes::LEASE_RELEASE
        .done(device(udid), verified)
        .after_read(after.as_ref())
        .print();
}

/// What a ledger's verdict, taken again after `lease reconcile`, says.
pub(super) fn settled(judged: Result<Admission, String>) -> (Option<Object>, Verified) {
    let admission = match judged {
        Ok(admission) => admission,
        Err(e) => {
            return (
                None,
                Verified::unread(format!("the ledger could not be read afterwards: {e}")),
            );
        }
    };
    let (word, owed, verified) = match &admission {
        Admission::Granted => ("free", 0, Verified::read_as_asked(&admission)),
        Admission::Adoptable => (
            "adoptable",
            0,
            Verified::unread(
                "a runner left serving is recorded, for the next command to adopt; nothing was closed",
            ),
        ),
        Admission::Denied(c) if c.holder_alive => (
            "held",
            0,
            Verified::unread(format!(
                "pid {} holds the device and is alive; nothing was settled",
                c.holder.pid
            )),
        ),
        Admission::Denied(c) => (
            "held",
            0,
            Verified::differs(
                Cause::Smix,
                ReadValue::of("held".into()),
                format!(
                    "the command that took the device (pid {}) has exited and something it \
                 recorded is still in use or cannot be read; nothing was settled",
                    c.holder.pid
                ),
            ),
        ),
        Admission::Reclaimable { cleanup, .. } => (
            "abandoned",
            cleanup.len(),
            Verified::differs(
                Cause::Smix,
                ReadValue::of(cleanup.len().into()),
                format!("{} close(s) are still owed", cleanup.len()),
            ),
        ),
    };
    (Some(fields!({ "ledger": word, "owed": owed })), verified)
}

/// `lease reconcile` ran to its end on `udid`.
pub(super) fn reconciled(leases: &LeaseDir, udid: &str) {
    let judged = store::collect_facts(leases, udid)
        .map(|facts| smix_lease::assess(&facts))
        .map_err(|e| e.to_string());
    let (after, verified) = settled(judged);
    // each case's text says what was and was not closed
    let result = changes::LEASE_RECONCILE
        .done(device(udid), verified)
        .noted();
    result.after_read(after.as_ref()).print();
}

/// What `lease prune` deleted, to look for again.
#[derive(Default)]
pub(super) struct Pruned {
    /// The one device looked at, when `--device` named one.
    pub(super) only: Option<String>,
    /// The ledgers deleted.
    pub(super) ledgers: Vec<String>,
    /// The ledgers kept with ended runner rows deleted from them.
    pub(super) rows_from: Vec<String>,
}

/// What listing the ledgers again says of the ones a prune deleted, and
/// `ended` runner rows still in the ledgers it deleted rows from.
pub(super) fn gone(
    removed: &[String],
    listed: Result<Vec<String>, String>,
    ended: Result<usize, String>,
) -> (Option<Object>, Verified) {
    let (listed, ended) = match (listed, ended) {
        (Ok(listed), Ok(ended)) => (listed, ended),
        (Err(e), _) | (_, Err(e)) => {
            return (
                None,
                Verified::unread(format!("the ledgers could not be read afterwards: {e}")),
            );
        }
    };
    let still: Vec<&String> = removed.iter().filter(|id| listed.contains(id)).collect();
    let verified = if !still.is_empty() {
        Verified::differs(
            Cause::Smix,
            ReadValue::of(serde_json::json!(still)),
            format!(
                "{} of the {} ledger(s) deleted are still listed",
                still.len(),
                removed.len()
            ),
        )
    } else if ended > 0 {
        Verified::differs(
            Cause::Smix,
            ReadValue::of(ended.into()),
            format!(
                "{ended} runner row(s) whose process has ended are still in a ledger they were deleted from"
            ),
        )
    } else {
        Verified::read_as_asked(&listed)
    };
    (
        Some(fields!({ "removed": removed, "stillThere": still })),
        verified,
    )
}

/// `lease prune` finished.
pub(super) fn pruned(leases: &LeaseDir, dry_run: bool, pruned: &Pruned) {
    let on = pruned.only.as_deref().and_then(device);
    if dry_run {
        changes::LEASE_PRUNE.done(on, rehearsed()).noted().print();
        return;
    }
    let listed = leases.device_ids().map_err(|e| e.to_string());
    let ended: Result<usize, String> = pruned.rows_from.iter().try_fold(0, |n, id| {
        let facts = store::collect_facts(leases, id).map_err(|e| e.to_string())?;
        Ok(n + facts.existing.as_ref().map_or(0, |held| {
            ended_of(&runner_rows(held, smix_lease::holder::probe_checked)).len()
        }))
    });
    let (after, verified) = gone(&pruned.ledgers, listed, ended);
    changes::LEASE_PRUNE
        .done(on, verified)
        .after_read(after.as_ref())
        .print();
}

/// What looking for each moved ledger and each recorded device again
/// says of a migration. `registered` fails when the registry could not
/// be read, which is not a device missing from it.
pub(super) fn arrived(
    ledgers: &[String],
    devices: &[String],
    here: impl Fn(&str) -> Result<bool, String>,
    registered: impl Fn(&str) -> Result<bool, String>,
) -> (Option<Object>, Verified) {
    let mut found = Vec::new();
    for id in ledgers {
        match here(id) {
            Ok(true) => found.push(id),
            Ok(false) => {}
            Err(e) => {
                return (
                    None,
                    Verified::unread(format!("{id}'s ledger could not be read afterwards: {e}")),
                );
            }
        }
    }
    let mut recorded = Vec::new();
    for alias in devices {
        match registered(alias) {
            Ok(true) => recorded.push(alias),
            Ok(false) => {}
            Err(e) => {
                return (
                    None,
                    Verified::unread(format!("the registry could not be read afterwards: {e}")),
                );
            }
        }
    }
    let missing = (ledgers.len() - found.len()) + (devices.len() - recorded.len());
    let verified = match missing {
        0 => Verified::read_as_asked(&recorded),
        n => Verified::differs(
            Cause::Smix,
            ReadValue::of(n.into()),
            format!(
                "{n} of the {} thing(s) moved are not in this machine's books",
                ledgers.len() + devices.len()
            ),
        ),
    };
    (
        Some(fields!({ "ledgers": found, "devices": recorded })),
        verified,
    )
}

/// `lease migrate` moved `ledgers` and recorded `devices`.
pub(super) fn migrated(leases: &LeaseDir, dry_run: bool, ledgers: &[String], devices: &[String]) {
    if dry_run {
        changes::LEASE_MIGRATE
            .done(None, rehearsed())
            .noted()
            .print();
        return;
    }
    // read from the file: this process's view of the registry was loaded
    // before the migration wrote it
    let registry = crate::registry_path()
        .map_err(|e| e.to_string())
        .and_then(|path| {
            smix_simctl::registry::SimRegistry::load(&path).map_err(|e| e.to_string())
        });
    let (after, verified) = arrived(
        ledgers,
        devices,
        |id| {
            store::read(leases, id)
                .map(|lease| lease.is_some())
                .map_err(|e| e.to_string())
        },
        |alias| match &registry {
            Ok(registry) => Ok(registry.lookup(alias).is_some()),
            Err(e) => Err(e.clone()),
        },
    );
    changes::LEASE_MIGRATE
        .done(None, verified)
        .after_read(after.as_ref())
        .print();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn why(verified: &Verified) -> &str {
        verified.why().expect("verified")
    }

    fn read(after: Option<Object>) -> serde_json::Value {
        serde_json::Value::Object(after.expect("something was read"))
    }

    #[test]
    fn a_claim_is_verified_by_its_reason_and_a_release_by_its_absence() {
        let held = || Ok(Some(Some("borrowed".to_string())));
        let (after, verified) = claim(Some("borrowed"), held());
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            read(after),
            json!({ "claimed": true, "reason": "borrowed" })
        );
        assert_eq!(
            why(&claim(Some("lent"), held()).1),
            r#"the ledger's claim gives the reason "borrowed", not the one asked for"#
        );
        assert_eq!(
            why(&claim(Some("lent"), Ok(Some(None))).1),
            "the ledger's claim gives no reason, not the one asked for"
        );
        assert!(why(&claim(Some("borrowed"), Ok(None)).1).contains("no claim"));

        let (after, verified) = claim(None, Ok(None));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(read(after), json!({ "claimed": false }));
        assert!(why(&claim(None, held()).1).contains("still holds a claim"));
        let (after, verified) = claim(None, Err("not JSON".into()));
        assert!(after.is_none());
        assert!(why(&verified).contains("not JSON"));
    }

    #[test]
    fn a_reconcile_is_verified_only_by_a_ledger_that_owes_nothing() {
        let (after, verified) = settled(Ok(Admission::Granted));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(read(after), json!({ "ledger": "free", "owed": 0 }));
        let (after, verified) = settled(Ok(Admission::Adoptable));
        assert!(why(&verified).contains("nothing was closed"));
        assert_eq!(read(after)["ledger"], "adoptable");
        let (after, verified) = settled(Err("EIO".into()));
        assert!(after.is_none());
        assert!(why(&verified).contains("EIO"));
    }

    #[test]
    fn a_prune_is_verified_by_a_listing_without_what_it_deleted() {
        let removed = ["A".to_string(), "B".to_string()];
        let (after, verified) = gone(&removed, Ok(vec!["C".into()]), Ok(0));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            read(after),
            json!({ "removed": ["A", "B"], "stillThere": [] })
        );

        let (after, verified) = gone(&removed, Ok(vec!["B".into(), "C".into()]), Ok(0));
        assert!(why(&verified).contains("1 of the 2 ledger(s)"));
        assert_eq!(read(after)["stillThere"], json!(["B"]));

        let (_, verified) = gone(&[], Ok(Vec::new()), Ok(2));
        assert!(why(&verified).contains("2 runner row(s)"));
        let (after, verified) = gone(&removed, Err("EACCES".into()), Ok(0));
        assert!(after.is_none());
        assert!(why(&verified).contains("EACCES"));
    }

    #[test]
    fn a_migration_is_verified_by_finding_each_thing_it_moved() {
        let ledgers = ["A".to_string(), "B".to_string()];
        let devices = ["dev".to_string()];
        let (after, verified) = arrived(&ledgers, &devices, |_| Ok(true), |_| Ok(true));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            read(after),
            json!({ "ledgers": ["A", "B"], "devices": ["dev"] })
        );
        let (after, verified) = arrived(&ledgers, &devices, |id| Ok(id == "A"), |_| Ok(false));
        assert!(why(&verified).contains("2 of the 3 thing(s)"));
        assert_eq!(read(after), json!({ "ledgers": ["A"], "devices": [] }));
        let (after, verified) = arrived(&ledgers, &devices, |_| Err("EIO".into()), |_| Ok(true));
        assert!(after.is_none());
        assert!(why(&verified).contains("A's ledger"));
        // a registry that could not be read is not a device missing from it
        let unread = |_: &str| Err("devices.json: not JSON".to_string());
        let (after, verified) = arrived(&ledgers, &devices, |_| Ok(true), unread);
        assert!(after.is_none());
        assert_eq!(
            why(&verified),
            "the registry could not be read afterwards: devices.json: not JSON"
        );
        // with no device recorded the registry is not asked
        let (_, verified) = arrived(&ledgers, &[], |_| Ok(true), |_| panic!("not asked"));
        assert_eq!(verified, Verified::read_in_a_test());
    }
}
