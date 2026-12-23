use super::*;
use smix_lease::store::{LeaseDir, lease_path, machine_root};

#[derive(Debug, thiserror::Error)]
pub(crate) enum CapsuleStateError {
    #[error(
        "this machine has no directory for capsule records: none of SMIX_MACHINE_DIR, \
         XDG_DATA_HOME and HOME is set"
    )]
    NoMachineDir,
    #[error("{operation} capsule {device}: {source}")]
    File {
        operation: &'static str,
        device: String,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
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

/// This machine's capsule records, one `<UDID>.json` per simulator that a
/// capsule is up on. A type rather than a `&Path`, which a workspace root
/// would fit.
#[derive(Debug)]
pub(crate) struct Records(LeaseDir);

impl Records {
    /// Under this machine's directory, whatever the working directory is.
    pub(crate) fn machine() -> Result<Self, CapsuleStateError> {
        let root = machine_root().ok_or(CapsuleStateError::NoMachineDir)?;
        Ok(Self(LeaseDir::at(root.join("capsules"))))
    }

    /// The records under `machine`, which a test names.
    #[cfg(test)]
    pub(crate) fn under(machine: &Path) -> Self {
        Self(LeaseDir::at(machine.join("capsules")))
    }

    /// The device's file, its name checked as a ledger's is.
    fn file(&self, udid: &str) -> Result<PathBuf, CapsuleStateError> {
        lease_path(&self.0, udid).map_err(|e| failed("name", udid, e))
    }

    /// Read one device's capsule record.
    ///
    /// `Ok(None)` is "no capsule here"; a record that exists but cannot be
    /// read is an error naming the device, so a damaged record is never
    /// mistaken for an absent one and torn down as if nothing were running.
    pub(crate) fn read(&self, udid: &str) -> Result<Option<CapsuleState>, CapsuleStateError> {
        let path = self.file(udid)?;
        let json = match std::fs::read_to_string(&path) {
            Ok(json) => json,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(failed("read", udid, format!("{}: {e}", path.display()))),
        };
        serde_json::from_str(&json)
            .map(Some)
            .map_err(|e| failed("read", udid, format!("{}: {e}", path.display())))
    }

    /// Write one device's capsule record: on disk before this returns,
    /// because the capsule it describes outlives the process.
    pub(super) fn write(&self, udid: &str, state: &CapsuleState) -> Result<(), CapsuleStateError> {
        use std::io::Write;
        let path = self.file(udid)?;
        let json = serde_json::to_vec_pretty(state).map_err(|e| failed("write", udid, e))?;
        // beside the file it replaces, so a writer that dies leaves the old one whole
        let tmp = self
            .0
            .path()
            .join(format!(".{udid}.{}.tmp", std::process::id()));
        std::fs::create_dir_all(self.0.path())
            .and_then(|()| std::fs::File::create(&tmp))
            .and_then(|mut file| file.write_all(&json).and_then(|()| file.sync_all()))
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|e| failed("write", udid, format!("{}: {e}", path.display())))
    }

    /// Forget one device's capsule record; one that is gone already is no
    /// failure.
    pub(crate) fn clear(&self, udid: &str) -> Result<(), CapsuleStateError> {
        let path = self.file(udid)?;
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(failed("clear", udid, format!("{}: {e}", path.display())))
            }
            Ok(()) | Err(_) => Ok(()),
        }
    }
}

fn failed(
    operation: &'static str,
    udid: &str,
    source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> CapsuleStateError {
    CapsuleStateError::File {
        operation,
        device: udid.to_owned(),
        source: source.into(),
    }
}

/// The capsule an smix before this one recorded for `udid` in the
/// checkout's store, when there is one. Evidence and nothing more: nothing
/// is taken down on its word, and this version neither writes nor deletes
/// it. A checkout with no store gets none.
pub(crate) fn store_record(
    root: &Path,
    udid: &str,
) -> Result<Option<OldRecord>, CapsuleStateError> {
    let at = root.join(".smix");
    let store =
        smix_store::Store::open_existing(&at).map_err(|source| CapsuleStateError::Open {
            root: root.to_owned(),
            source,
        })?;
    let Some(store) = store else {
        return Ok(None);
    };
    let recorded = store
        .capsules()
        .get_json::<CapsuleState>(udid)
        .map_err(|source| CapsuleStateError::record("read", udid, source))?;
    Ok(recorded.map(|state| OldRecord {
        path: at.join("kv"),
        runner_port: state.runner_port,
    }))
}

/// Where an older smix recorded a device's capsule in the workspace: a file
/// of its own, or the workspace's store.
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
