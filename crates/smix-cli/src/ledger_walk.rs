//! One device's ledger, read on a walk over every ledger on the machine.
//!
//! The walks in `cleanup`, `status` and the settings restore used to
//! `continue` past a ledger they could not read, so the device it named
//! was left out without a word: never cleaned up, never restored, never
//! listed. A ledger that cannot be read is a failure to say.

use smix_lease::Lease;
use smix_lease::store::{LeaseDir, LeaseError};

/// What a walk found for one device.
#[derive(Debug)]
pub(crate) enum Entry {
    /// No ledger (it went between the listing and the read).
    Absent,
    Lease(Box<Lease>),
    /// The ledger could not be read; the sentence to say about it.
    Unreadable(String),
}

/// Judge one read of `id`'s ledger.
pub(crate) fn entry(leases: &LeaseDir, id: &str, read: Result<Option<Lease>, LeaseError>) -> Entry {
    match read {
        Ok(Some(lease)) => Entry::Lease(Box::new(lease)),
        Ok(None) => Entry::Absent,
        Err(e) => {
            let look = smix_lease::store::lease_path(leases, id).map_or_else(
                |_| String::new(),
                |p| format!("; `cat {}` shows it", p.display()),
            );
            Entry::Unreadable(format!("{id}: its ledger could not be read: {e}{look}"))
        }
    }
}

/// Every device with a ledger, or the sentence to say when the ledger
/// directory cannot be listed.
pub(crate) fn device_ids(leases: &LeaseDir) -> Result<Vec<String>, String> {
    leases
        .device_ids()
        .map_err(|e| format!("the device ledgers could not be listed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ledger_that_cannot_be_read_is_said_not_skipped() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let leases = LeaseDir::at(tmp.path());
        let ledger = tmp.path().join("UDID-BAD.json");
        std::fs::write(&ledger, "{not json").expect("write");
        let read = smix_lease::store::read(&leases, "UDID-BAD");
        match entry(&leases, "UDID-BAD", read) {
            Entry::Unreadable(said) => {
                assert!(said.contains("UDID-BAD"), "{said}");
                assert!(
                    said.contains(&format!("cat {}", ledger.display())),
                    "{said}"
                );
            }
            other => panic!("expected Unreadable, got {other:?}"),
        }
        assert!(matches!(
            entry(&leases, "UDID-NONE", Ok(None)),
            Entry::Absent
        ));
        let lease: Lease = serde_json::from_value(serde_json::json!({
            "deviceId": "UDID-OK",
            "holder": {"pid": 1, "startedAt": "x", "cmd": "smix run"},
            "acquiredAt": "a", "heartbeatAt": "a", "resources": []
        }))
        .expect("a lease");
        assert!(matches!(
            entry(&leases, "UDID-OK", Ok(Some(lease))),
            Entry::Lease(_)
        ));
    }
}
