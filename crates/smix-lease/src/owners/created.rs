//! Which devices `smix sim create` made on this machine.
//!
//! `smix sim delete` removes a whole device, so it only removes one smix
//! made: a simulator somebody set up by hand, or an AVD another tool
//! wrote, is not smix's to throw away. The record is a fact about this
//! machine and lives under the machine directory, never in a checkout.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One device `smix sim create` made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Created {
    /// `ios` or `android`.
    pub platform: String,
    /// When it was made, RFC 3339.
    pub at: String,
}

/// Why a device record was not written, read or removed.
#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    /// The id cannot be a file name.
    #[error("{id:?} cannot name a device record")]
    NotAName {
        /// What was given as the device's id.
        id: String,
    },
    /// The record or its directory could not be read, written or removed.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file or directory.
        path: PathBuf,
        /// What the system said.
        #[source]
        source: std::io::Error,
    },
    /// The record is there and is not one.
    #[error("{} is not a device record: {source}", path.display())]
    Malformed {
        /// The record's file.
        path: PathBuf,
        /// What the parser said.
        #[source]
        source: serde_json::Error,
    },
    /// The record could not be put into bytes.
    #[error("{0}")]
    Unwritable(#[source] serde_json::Error),
}

fn path(machine: &Path, id: &str) -> Result<PathBuf, RecordError> {
    let plain = !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\']);
    if !plain {
        return Err(RecordError::NotAName { id: id.to_string() });
    }
    Ok(machine.join("created").join(id))
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> RecordError + '_ {
    move |source| RecordError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Write down that smix made device `id` (a simulator's UDID, an AVD's
/// name) for `platform`.
///
/// # Errors
///
/// `id` cannot be a file name, or the record could not be written.
pub fn record_created(machine: &Path, id: &str, platform: &str) -> Result<(), RecordError> {
    let at = path(machine, id)?;
    let dir = at.parent().expect("a record path has a parent");
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    let body = serde_json::to_vec(&Created {
        platform: platform.to_string(),
        at: crate::store::now_rfc3339(),
    })
    .map_err(RecordError::Unwritable)?;
    std::fs::write(&at, body).map_err(io(&at))
}

/// The record for `id`; `Ok(None)` when smix did not make it.
///
/// # Errors
///
/// The record exists and could not be read or understood: that is not
/// read as "smix did not make it".
pub fn created(machine: &Path, id: &str) -> Result<Option<Created>, RecordError> {
    let at = path(machine, id)?;
    match std::fs::read(&at) {
        Ok(b) => serde_json::from_slice(&b)
            .map(Some)
            .map_err(|source| RecordError::Malformed { path: at, source }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io(&at)(e)),
    }
}

/// Did smix make `id`?
///
/// # Errors
///
/// As [`created`].
pub fn created_by_smix(machine: &Path, id: &str) -> Result<bool, RecordError> {
    created(machine, id).map(|c| c.is_some())
}

/// Forget that smix made `id`, once it is gone.
///
/// # Errors
///
/// The record exists and could not be removed.
pub fn forget_created(machine: &Path, id: &str) -> Result<(), RecordError> {
    let at = path(machine, id)?;
    match std::fs::remove_file(&at) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(&at)(e)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_device_is_known_until_it_is_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!created_by_smix(dir.path(), "U-1").unwrap());
        record_created(dir.path(), "U-1", "ios").unwrap();
        assert!(created_by_smix(dir.path(), "U-1").unwrap());
        assert_eq!(created(dir.path(), "U-1").unwrap().unwrap().platform, "ios");
        forget_created(dir.path(), "U-1").unwrap();
        assert!(!created_by_smix(dir.path(), "U-1").unwrap());
    }

    #[test]
    fn a_record_that_cannot_be_read_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("created")).unwrap();
        std::fs::write(dir.path().join("created").join("U-2"), b"{not json").unwrap();
        let err = created_by_smix(dir.path(), "U-2").unwrap_err();
        assert!(matches!(err, RecordError::Malformed { .. }), "{err}");
        let said = err.to_string();
        assert!(said.contains("U-2 is not a device record: "), "{said}");
    }

    #[test]
    fn an_id_that_is_a_path_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["", "..", "a/b"] {
            let refused = record_created(dir.path(), bad, "ios").unwrap_err();
            assert!(matches!(refused, RecordError::NotAName { .. }), "{bad:?}");
            assert_eq!(
                created_by_smix(dir.path(), bad).unwrap_err().to_string(),
                format!("{bad:?} cannot name a device record")
            );
        }
    }
}
