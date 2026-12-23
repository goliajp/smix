//! Opening a registry's store, and folding in the `sims.json` beside it.

use super::*;
use std::cell::OnceCell;

/// The registry an older smix kept in `dir`, beside where the store is.
pub(super) fn file_beside(dir: &Path) -> PathBuf {
    dir.join("sims.json")
}

/// The store under `path` for a read: `None`, and nothing created, when
/// there is neither a store nor a legacy file to fold in.
pub(super) fn read_store(path: &Path) -> Result<Option<smix_store::Store>, RegistryError> {
    let dir = smix_dir(path);
    if file_beside(&dir).is_file() {
        return open_store(path).map(Some);
    }
    smix_store::Store::open_existing(&dir).map_err(io_at(&dir))
}

/// Open the store under `path` and fold in any legacy `sims.json`
/// sitting beside it.
///
/// The legacy file is read, never written and never removed: a user who
/// has to go back to a pre-store smix must still find their registry.
///
/// An opt-in is not taken over from it. A phone's row arrives with the
/// answer the device has here already, and refused when it is not held:
/// the file brings back a name somebody unregistered, and must not bring
/// back what was allowed under it.
pub(super) fn open_store(path: &Path) -> Result<smix_store::Store, RegistryError> {
    let dir = smix_dir(path);
    std::fs::create_dir_all(&dir).map_err(|source| RegistryError::Io {
        path: dir.display().to_string(),
        source,
    })?;
    let store = smix_store::Store::open(&dir).map_err(io_at(&dir))?;
    let legacy = file_beside(&dir);
    let own = OnceCell::new();
    let arriving = |row: &serde_json::Value| {
        let Ok(sim) = serde_json::from_value::<RegisteredSim>(row.clone()) else {
            return row.clone();
        };
        // rows that do not read hold no device to take an answer from
        let own = own.get_or_init(|| SimRegistry::rows_in(&store, path).unwrap_or_default());
        let sim = own.arriving(sim);
        let mut row = row.clone();
        if sim.kind.is_physical() {
            row["kind"] = serde_json::json!(sim.kind);
            row["destructiveOptIn"] = serde_json::json!(sim.destructive_opt_in);
        }
        row
    };
    smix_store::import_legacy_records_as(&store.sims(), &legacy, "sims", arriving).map_err(
        |e| RegistryError::Malformed {
            path: legacy.display().to_string(),
            detail: e.to_string(),
        },
    )?;
    Ok(store)
}

/// The identifiers the `sims.json` beside the registry at `path` says are
/// allowed, when there is one: not an opt-in, only why none is seen.
pub(super) fn said_allowed_beside(path: &Path) -> Option<(PathBuf, Vec<String>)> {
    let file = file_beside(&smix_dir(path));
    let book = serde_json::from_slice::<LegacyBook>(&std::fs::read(&file).ok()?).ok()?;
    let ids = book
        .sims
        .into_values()
        .filter(|row| row.destructive_opt_in.is_on())
        .map(|row| row.udid)
        .collect();
    Some((file, ids))
}
