use super::*;

/// The device, when anything says which kind it is: a row can be of a phone
/// nobody registered.
fn of_known_kind(id: &str) -> Option<crate::outcome::Device> {
    let known = crate::running_devices::kind_known(&crate::load_registry().registry, id);
    known.and_then(|_| device(id))
}

/// What the ledger read again after `lease clear` says.
fn nothing_recorded(id: &str, read: Result<bool, String>) -> (Option<Object>, Verified) {
    match read {
        Err(e) => (
            None,
            Verified::unread(format!("the ledger could not be read afterwards: {e}")),
        ),
        Ok(recorded) => {
            let verified = if recorded {
                Verified::differs(
                    Cause::Smix,
                    ReadValue::of(true.into()),
                    "the ledger is there again after it was cleared",
                )
            } else {
                Verified::read_as_asked(&recorded)
            };
            (Some(fields!({ "id": id, "recorded": recorded })), verified)
        }
    }
}

/// `lease clear` took `removed` away, or found nothing recorded.
pub(in crate::lease_cmd) fn cleared(
    leases: &LeaseDir,
    id: &str,
    removed: Option<serde_json::Value>,
) {
    let read = store::read(leases, id)
        .map(|lease| lease.is_some())
        .map_err(|e| e.to_string());
    let (after, verified) = nothing_recorded(id, read);
    changes::LEASE_CLEAR
        .done(of_known_kind(id), verified)
        .after_read(after.as_ref())
        .with(&fields!({ "removed": removed, "setAside": null }))
        .print();
}

/// `lease clear` gave a ledger that does not parse the name `kept`.
pub(in crate::lease_cmd) fn set_aside(id: &str, path: &Path, kept: &Path) {
    let read = path
        .try_exists()
        .and_then(|there| Ok(there || !kept.try_exists()?))
        .map_err(|e| e.to_string());
    let (after, verified) = nothing_recorded(id, read);
    changes::LEASE_CLEAR
        .done(of_known_kind(id), verified)
        .after_read(after.as_ref())
        .with(&fields!({ "removed": null, "setAside": kept }))
        .print();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clear_is_verified_by_a_ledger_that_is_gone() {
        let (after, verified) = nothing_recorded("A", Ok(false));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(after.expect("read")["recorded"], false);
        let (_, verified) = nothing_recorded("A", Ok(true));
        assert!(verified.why().expect("differs").contains("there again"));
        let (after, verified) = nothing_recorded("A", Err("EIO".into()));
        assert!(after.is_none());
        assert!(verified.why().expect("unread").contains("EIO"));
    }

    #[test]
    fn a_ledger_still_there_fails_the_clear() {
        let (after, verified) = nothing_recorded("A", Ok(true));
        let result = changes::LEASE_CLEAR
            .done(device("A"), verified)
            .after_read(after.as_ref());
        crate::outcome::held::result_fails_on_what_it_read(result, "lease clear");
    }
}
