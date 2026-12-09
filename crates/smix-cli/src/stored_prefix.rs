//! The runner bundle id prefix this machine keeps for a physical iPhone,
//! and what goes with a device when its last alias is unregistered.
//!
//! Kept by the device's id under the machine directory, never in the
//! registry row and never in a checkout.

use smix_lease::owners::runner_bundle_prefix as kept;
use smix_lease::store::LeaseDir;
use std::path::PathBuf;

fn machine() -> Option<PathBuf> {
    smix_lease::store::machine_root()
}

/// Whether this machine has somewhere to keep a prefix.
///
/// # Errors
///
/// It has not: said before a registration that carries one writes anything.
pub(crate) fn can_be_kept() -> Result<(), String> {
    machine().map(|_| ()).ok_or_else(|| {
        "--runner-bundle-prefix: this machine has no directory for smix's records (none of \
         SMIX_MACHINE_DIR, XDG_DATA_HOME and HOME is set), and the prefix is kept there"
            .to_string()
    })
}

/// The prefix kept for device `id`. A machine with no directory for
/// records keeps none.
///
/// # Errors
///
/// The file is there and does not read as a prefix.
pub(crate) fn stored(id: &str) -> Result<Option<String>, String> {
    match machine() {
        Some(machine) => kept::recorded(&machine, id),
        None => Ok(None),
    }
}

/// What a registration leaves kept for device `id`: the prefix it was
/// given, or none.
///
/// # Errors
///
/// The file could not be written or removed.
pub(crate) fn set(id: &str, prefix: Option<&str>) -> Result<(), String> {
    match (machine(), prefix) {
        (Some(machine), Some(prefix)) => kept::record(&machine, id, prefix),
        (Some(machine), None) => kept::forget(&machine, id),
        (None, Some(_)) => can_be_kept(),
        (None, None) => Ok(()),
    }
}

/// Remove what this machine keeps by the id of a device no alias names any
/// more: its prefix, and the record of how its runner was signed. Each is
/// looked for again after it is removed.
///
/// # Errors
///
/// Every file that could not be removed, by name.
pub(crate) fn forget_device(id: &str) -> Result<(), String> {
    let (Some(machine), Some(leases)) = (machine(), LeaseDir::machine()) else {
        return Ok(());
    };
    let build_record = || {
        use smix_capsule::runner::build_record;
        build_record::remove(&leases, id).map_err(|e| e.to_string())?;
        let at = build_record::path(&leases, id).map_err(|e| e.to_string())?;
        match at.try_exists() {
            Ok(false) => Ok(()),
            Ok(true) => Err(format!(
                "{} is still there after it was removed",
                at.display()
            )),
            Err(e) => Err(format!("{}: {e}", at.display())),
        }
    };
    let failed: Vec<String> = [kept::forget(&machine, id), build_record()]
        .into_iter()
        .filter_map(Result::err)
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}
