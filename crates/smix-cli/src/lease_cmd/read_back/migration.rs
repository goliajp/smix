//! What a lease migration reads again after it moved ledgers and
//! recorded devices.

use super::*;

/// What looking for each moved ledger and each recorded device again
/// says of a migration. `registered` fails when the registry could not
/// be read, which is not a device missing from it.
pub(in crate::lease_cmd) fn arrived(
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

/// `lease migrate` moved `ledgers` and recorded what `report` says.
pub(in crate::lease_cmd) fn migrated(
    leases: &LeaseDir,
    dry_run: bool,
    ledgers: &[String],
    report: &smix_simctl::registry::MigrationReport,
) {
    let opt_ins = crate::registry_migrate::opt_ins(report);
    if dry_run {
        let result = changes::LEASE_MIGRATE.done(None, rehearsed()).noted();
        result.with(&opt_ins).print();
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
        &report.added,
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
        .with(&opt_ins)
        .print();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_ledger_not_found_again_fails_the_migration() {
        let (_, verified) = arrived(&["U".to_owned()], &[], |_| Ok(false), |_| Ok(true));
        let result = changes::LEASE_MIGRATE.done(None, verified);
        crate::outcome::held::result_fails_on_what_it_read(result, "lease migrate");
    }
}
