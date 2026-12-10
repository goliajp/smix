use super::*;

#[derive(Debug, thiserror::Error)]
pub(crate) enum CapsuleStateError {
    #[error("open capsule store under {root}: {source}")]
    Open {
        root: PathBuf,
        source: smix_store::StoreError,
    },
    #[error("{operation} capsule {device}: {source}")]
    Record {
        operation: &'static str,
        device: String,
        source: smix_store::StoreError,
    },
    #[error("read {path}: {source}")]
    ReadLegacy {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("deserialize {path}: {source}")]
    DecodeLegacy {
        path: PathBuf,
        source: serde_json::Error,
    },
}

impl CapsuleStateError {
    fn record(operation: &'static str, device: &str, source: smix_store::StoreError) -> Self {
        Self::Record {
            operation,
            device: device.to_owned(),
            source,
        }
    }
}

/// Open the store for capsule records.
pub(super) fn open_store(root: &Path) -> Result<smix_store::Store, CapsuleStateError> {
    smix_store::Store::open(&root.join(".smix")).map_err(|source| CapsuleStateError::Open {
        root: root.to_owned(),
        source,
    })
}

/// Read one device's capsule record.
///
/// `Ok(None)` is "no capsule here"; a record that exists but cannot be
/// read is an error naming the device, so a damaged record is never
/// mistaken for an absent one and torn down as if nothing were running.
pub(crate) fn read_state(
    root: &Path,
    udid: &str,
) -> Result<Option<CapsuleState>, CapsuleStateError> {
    open_store(root)?
        .capsules()
        .get_json::<CapsuleState>(udid)
        .map_err(|source| CapsuleStateError::record("read", udid, source))
}

/// The file an smix before the store kept a device's capsule in, when it
/// is still in the workspace.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OldRecord {
    pub(crate) path: PathBuf,
    /// The runner port it names: where a runner may still be.
    pub(crate) runner_port: u16,
}

/// Read the device's old capsule file. It is evidence and nothing more:
/// it is not a capsule that is up, nothing is taken down on its word, and
/// this version neither writes nor deletes it.
pub(crate) fn old_record(root: &Path, udid: &str) -> Result<Option<OldRecord>, CapsuleStateError> {
    let path = state_path(root, udid);
    let json = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(CapsuleStateError::ReadLegacy { path, source }),
    };
    match serde_json::from_str::<CapsuleState>(&json) {
        Ok(state) => Ok(Some(OldRecord {
            path,
            runner_port: state.runner_port,
        })),
        Err(source) => Err(CapsuleStateError::DecodeLegacy { path, source }),
    }
}

/// Write one device's capsule record.
///
/// The file this replaces was the one atomic, fully error-checked
/// writer in the tree (tmp + rename, every step mapped). Nothing here
/// may be quieter than that: every failure is returned, and the record
/// is on disk before this returns, because the capsule it describes
/// outlives the process.
pub(super) fn write_state(
    root: &Path,
    udid: &str,
    state: &CapsuleState,
) -> Result<(), CapsuleStateError> {
    let store = open_store(root)?;
    store
        .capsules()
        .put_json(udid, state)
        .map_err(|source| CapsuleStateError::record("write", udid, source))?;
    store
        .sync()
        .map_err(|source| CapsuleStateError::record("persist", udid, source))
}

/// Forget one device's capsule record.
pub(crate) fn clear_state(root: &Path, udid: &str) -> Result<(), CapsuleStateError> {
    let store = open_store(root)?;
    store
        .capsules()
        .delete(udid)
        .map_err(|source| CapsuleStateError::record("clear", udid, source))?;
    store
        .sync()
        .map_err(|source| CapsuleStateError::record("persist", udid, source))
}
