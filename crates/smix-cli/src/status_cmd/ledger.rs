//! The ledgers' half of `smix status`: one row per device with a ledger.

use std::collections::BTreeMap;

use smix_lease::Lease;
use smix_lease::store::LeaseDir;

use super::{DeviceRow, Holder};

/// What reading the ledgers gave, beside the rows.
#[derive(Default)]
pub(super) struct Read {
    /// What could not be read, each one said on its device's row too.
    pub(super) unreadable: Vec<String>,
    /// Every ledger that was read, for the runners' half.
    pub(super) leases: Vec<(String, Lease)>,
    pub(super) dir: Option<LeaseDir>,
}

/// Fill `rows` from every ledger on the machine, or from `only`'s.
pub(super) fn rows(rows: &mut BTreeMap<String, DeviceRow>, only: Option<&str>) -> Read {
    let leases = match smix_capsule::runner::machine_leases() {
        Ok(l) => l,
        Err(e) => {
            return Read {
                unreadable: vec![e],
                ..Read::default()
            };
        }
    };
    let ids = match crate::ledger_walk::device_ids(&leases) {
        Ok(ids) => ids,
        Err(e) => {
            return Read {
                unreadable: vec![e],
                ..Read::default()
            };
        }
    };
    let mut out = Read::default();
    for id in ids {
        if only.is_some_and(|o| o != id) {
            continue;
        }
        let read = smix_lease::store::read(&leases, &id);
        if let Ok(Some(lease)) = &read {
            out.leases.push((id.clone(), lease.clone()));
        }
        let owners = smix_lease::owners::read(&leases, &id).map_err(|e| e.to_string());
        let Some(row) = ledger_row(
            crate::ledger_walk::entry(&leases, &id, read),
            owners,
            smix_lease::holder::probe_checked,
        ) else {
            continue;
        };
        out.unreadable
            .extend(row.unreadable.iter().map(|why| format!("{id}: {why}")));
        let into = rows.entry(id.clone()).or_default();
        *into = DeviceRow { id, ..row };
    }
    out.dir = Some(leases);
    out
}

/// One device's row from its ledger, its owner rows and a way to probe
/// the holder; `None` when there is no ledger.
pub(super) fn ledger_row(
    entry: crate::ledger_walk::Entry,
    owners: Result<smix_lease::owners::Owners, String>,
    probe: impl Fn(
        &smix_lease::ProcIdentity,
    ) -> Result<smix_lease::HolderProbe, smix_lease::procinfo::ProcUnreadable>,
) -> Option<DeviceRow> {
    let mut row = DeviceRow::default();
    let lease = match entry {
        crate::ledger_walk::Entry::Absent => return None,
        crate::ledger_walk::Entry::Unreadable(why) => {
            row.unreadable = Some(why);
            return Some(row);
        }
        crate::ledger_walk::Entry::Lease(lease) => lease,
    };
    row.since = Some(lease.acquired_at.clone());
    row.heartbeat = Some(lease.heartbeat_at.clone());
    let held = probe(&lease.holder);
    row.holder = Some(Holder {
        pid: lease.holder.pid,
        alive: held
            .as_ref()
            .ok()
            .map(|p| p.pid_exists && p.identity_matches),
        cmd: smix_lease::store::redacted(&lease.holder.cmd),
        unverifiable: held.err().map(|e| e.0),
    });
    let mut claimed = false;
    for r in lease.known_resources() {
        match r {
            smix_lease::Resource::Booted { by_us: true } => row.booted_by_smix = true,
            smix_lease::Resource::Claimed { at, .. } => {
                claimed = true;
                row.claimed_at = Some(at.clone());
            }
            smix_lease::Resource::Runner { port, .. }
            | smix_lease::Resource::AndroidRunner { port, .. } => row.runner_ports.push(*port),
            smix_lease::Resource::Environment { changes } => row.changed = changes.clone(),
            _ => {}
        }
    }
    // a boot outranks a claim: it also says who may switch the device off
    row.owner = if row.booted_by_smix {
        Some("smix")
    } else if claimed {
        Some("claim")
    } else {
        None
    };
    match owners {
        Ok(owners) => row.owners = owners.rows.into_iter().map(|o| (o.kind, o.owner)).collect(),
        Err(why) => row.unreadable = Some(format!("its owner rows could not be read: {why}")),
    }
    Some(row)
}

#[cfg(test)]
mod tests {
    use super::super::display::render_rows;
    use super::*;

    fn lease(resources: serde_json::Value) -> crate::ledger_walk::Entry {
        let lease: Lease = serde_json::from_value(serde_json::json!({
            "deviceId": "UDID-OK",
            "holder": {"pid": 7, "startedAt": "x", "cmd": "smix run"},
            "acquiredAt": "a", "heartbeatAt": "b", "resources": resources
        }))
        .expect("a lease");
        crate::ledger_walk::Entry::Lease(Box::new(lease))
    }

    #[test]
    fn a_ledger_that_cannot_be_read_is_a_row_that_says_so() {
        let never = |_: &smix_lease::ProcIdentity| -> Result<_, _> { unreachable!() };
        let row = ledger_row(
            crate::ledger_walk::Entry::Unreadable("UDID-BAD: lease ledger malformed".into()),
            Ok(smix_lease::owners::Owners::default()),
            never,
        );
        let Some(row) = row else {
            panic!("an unreadable ledger left its device out of status");
        };
        let out = render_rows(&[DeviceRow {
            id: "UDID-BAD".into(),
            ..row
        }]);
        assert!(
            out.contains("unreadable: UDID-BAD: lease ledger malformed"),
            "{out}"
        );
        assert!(
            ledger_row(
                crate::ledger_walk::Entry::Absent,
                Ok(Default::default()),
                never
            )
            .is_none()
        );
    }

    #[test]
    fn a_holder_whose_process_cannot_be_read_is_unknown_not_gone() {
        let row = ledger_row(lease(serde_json::json!([])), Ok(Default::default()), |_| {
            Err(smix_lease::procinfo::ProcUnreadable("ps: EIO".into()))
        })
        .expect("a row");
        let json = serde_json::to_value(&row).expect("json");
        assert_eq!(json["holder"]["alive"], serde_json::Value::Null, "{json}");
        assert_eq!(row.heartbeat.as_deref(), Some("b"));
        assert!(render_rows(&[row]).contains("(unverifiable: ps: EIO)"));
    }

    #[test]
    fn who_answers_for_a_device_is_read_from_its_boot_and_claim_rows() {
        let gone = |_: &smix_lease::ProcIdentity| {
            Ok(smix_lease::HolderProbe {
                pid_exists: false,
                identity_matches: false,
            })
        };
        let owner = |resources| {
            ledger_row(lease(resources), Ok(Default::default()), gone)
                .expect("a row")
                .owner
        };
        let claim = serde_json::json!({"kind": "claimed", "at": "t"});
        let claimed = ledger_row(
            lease(serde_json::json!([claim.clone()])),
            Ok(Default::default()),
            gone,
        )
        .expect("a row");
        assert_eq!(claimed.claimed_at.as_deref(), Some("t"));
        let json = serde_json::to_value(&claimed).expect("json");
        assert_eq!(json["claimedAt"], "t", "{json}");
        let boot = serde_json::json!({"kind": "booted", "byUs": true});
        assert_eq!(owner(serde_json::json!([boot.clone()])), Some("smix"));
        assert_eq!(owner(serde_json::json!([claim.clone()])), Some("claim"));
        assert_eq!(owner(serde_json::json!([claim, boot])), Some("smix"));
        assert_eq!(
            owner(serde_json::json!([{"kind": "booted", "byUs": false}])),
            None
        );
        assert_eq!(owner(serde_json::json!([])), None);
    }
}
