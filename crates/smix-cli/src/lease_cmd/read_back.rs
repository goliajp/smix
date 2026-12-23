//! A lease command reads the ledger again after it wrote it, and says
//! whether what is there now is what it was asked for.

use super::*;
use crate::cmd::host_read_back::{Object, device, rehearsed};
use crate::outcome::{Outcome, Verified, changes, fields};
use smix_error::Cause;
use smix_lease::Resource;
use smix_runner_wire::{ReadOutcome, ReadValue};

mod cleared;
pub(super) use cleared::{cleared, set_aside};
mod kept;
use kept::Kept;
mod migration;
pub(super) use migration::migrated;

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

/// What a ledger's verdict, taken again after `lease reconcile` with the
/// rows it left, says. The rows are there only beside a verdict that reads
/// as asked: in any other case nothing says the ledger was settled.
fn settled(
    judged: Result<(Admission, Vec<Kept>), String>,
) -> (Option<Object>, Verified, Option<Vec<Kept>>) {
    let (admission, rows) = match judged {
        Ok(judged) => judged,
        Err(e) => {
            return (
                None,
                Verified::unread(format!("the ledger could not be read afterwards: {e}")),
                None,
            );
        }
    };
    let (word, owed, verified) = match &admission {
        Admission::Granted => ("free", 0, Verified::read_as_asked(&admission)),
        Admission::Adoptable => ("adoptable", 0, Verified::read_as_asked(&admission)),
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
    let kept = (verified.read_outcome() == ReadOutcome::Matched).then_some(rows);
    let after = fields!({ "ledger": word, "owed": owed });
    (Some(after), verified, kept)
}

/// `lease reconcile` ran to its end on `udid`.
pub(super) fn reconciled(leases: &LeaseDir, udid: &str) {
    let judged = store::collect_facts(leases, udid)
        .map(|facts| {
            let admission = smix_lease::assess(&facts);
            let rows = match (&facts.existing, &admission) {
                (Some(held), Admission::Granted | Admission::Adoptable) => {
                    kept::rows(leases, &held.lease)
                }
                (Some(_), Admission::Denied(_) | Admission::Reclaimable { .. }) | (None, _) => {
                    Vec::new()
                }
            };
            (admission, rows)
        })
        .map_err(|e| e.to_string());
    let (after, verified, kept) = settled(judged);
    reconcile_result(udid, after.as_ref(), verified, kept).print();
}

fn reconcile_result(
    udid: &str,
    after: Option<&Object>,
    verified: Verified,
    kept: Option<Vec<Kept>>,
) -> Outcome {
    // each case's text says what was and was not closed
    let result = changes::LEASE_RECONCILE
        .done(device(udid), verified)
        .noted()
        .after_read(after);
    match kept {
        Some(kept) => result.with(&fields!({ "kept": kept })),
        None => result,
    }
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

#[cfg(test)]
mod tests {
    use super::migration::arrived;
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

    fn runner_and_boot() -> Vec<Kept> {
        let row = |kind: &str, why| Kept {
            device: "A".into(),
            kind: kind.into(),
            pid: None,
            port: None,
            started_at_ms: None,
            why,
        };
        vec![
            Kept {
                pid: Some(41),
                port: Some(22087),
                started_at_ms: Some(1_765_500_000_000),
                ..row(
                    "runner",
                    "a runner left serving, for the next command to adopt",
                )
            },
            row(
                "booted",
                "a record of the device's state, not something to close",
            ),
        ]
    }

    /// What `lease reconcile --json` prints for the ledger judged so.
    fn printed(judged: Result<(Admission, Vec<Kept>), String>) -> String {
        let (after, verified, kept) = settled(judged);
        serde_json::to_string(&reconcile_result("A", after.as_ref(), verified, kept))
            .expect("a result serializes")
    }

    #[test]
    fn a_runner_left_serving_is_verified_and_listed_with_why() {
        let said = printed(Ok((Admission::Adoptable, runner_and_boot())));
        assert!(
            said.contains(
                r#""after":{"ledger":"adoptable","owed":0},"verified":true,"why":null,"readOutcome":"matched""#
            ),
            "{said}"
        );
        assert!(
            said.contains(
                r#""kept":[{"device":"A","kind":"runner","pid":41,"port":22087,"startedAtMs":1765500000000,"why":"a runner left serving, for the next command to adopt"},{"device":"A","kind":"booted","pid":null,"port":null,"startedAtMs":null,"why":"a record of the device's state, not something to close"}]"#
            ),
            "{said}"
        );
    }

    #[test]
    fn a_free_ledger_lists_the_rows_it_still_has() {
        let said = printed(Ok((Admission::Granted, Vec::new())));
        assert!(
            said.contains(r#""after":{"ledger":"free","owed":0},"verified":true"#),
            "{said}"
        );
        assert!(said.contains(r#""kept":[]"#), "{said}");
        let boot = runner_and_boot().split_off(1);
        let said = printed(Ok((Admission::Granted, boot)));
        assert!(
            said.contains(
                r#""kept":[{"device":"A","kind":"booted","pid":null,"port":null,"startedAtMs":null,"why":"a record of the device's state, not something to close"}]"#
            ),
            "{said}"
        );
    }

    #[test]
    fn a_device_still_held_lists_nothing_as_kept() {
        let held = Admission::Denied(smix_lease::Contention {
            holder: smix_lease::ProcIdentity {
                pid: 41,
                started_at: "Thu Aug  6 10:00:00 2026".into(),
                cmd: "smix run a.yaml".into(),
            },
            acquired_at: "2026-08-06T10:00:00Z".into(),
            holder_alive: true,
        });
        let said = printed(Ok((held, runner_and_boot())));
        assert!(said.contains(r#""verified":false"#), "{said}");
        assert!(said.contains("pid 41 holds the device"), "{said}");
        assert!(!said.contains(r#""kept""#), "{said}");
    }

    #[test]
    fn a_ledger_that_could_not_be_read_lists_nothing_as_kept() {
        let said = printed(Err("EIO".into()));
        assert!(said.contains(r#""after":null,"verified":false"#), "{said}");
        assert!(said.contains("EIO"), "{said}");
        assert!(!said.contains(r#""kept""#), "{said}");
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

    #[test]
    fn a_claim_the_ledger_does_not_hold_fails() {
        let (_, verified) = claim(Some("lent"), Ok(None));
        crate::outcome::held::result_fails_on_what_it_read(
            changes::LEASE_CLAIM.done(None, verified),
            "lease claim",
        );
    }
}
