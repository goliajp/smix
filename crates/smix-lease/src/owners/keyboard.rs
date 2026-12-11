//! Which simulators had a hardware keyboard connected through smix.
//!
//! A simulator can report a connected keyboard nobody asked smix for: one
//! set on stays connected across a reboot. So a key is sent as a hardware
//! key only where the caller connected the keyboard through smix, and this
//! is where that is written down. The record is a fact about this machine and lives under the
//! machine directory, never in a checkout.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::created::RecordError;

/// One simulator whose hardware keyboard smix connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyboardSet {
    /// When it was connected, RFC 3339.
    pub at: String,
}

fn path(machine: &Path, id: &str) -> Result<PathBuf, RecordError> {
    let plain = !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\']);
    if !plain {
        return Err(RecordError::NotAName { id: id.to_string() });
    }
    Ok(machine.join("hardware-keyboard").join(id))
}

/// Write down that smix connected the hardware keyboard of simulator `id`.
///
/// # Errors
///
/// `id` cannot be a file name, or the record could not be written.
pub fn record_set(machine: &Path, id: &str) -> Result<(), RecordError> {
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| RecordError::Io { path, source }
    };
    let at = path(machine, id)?;
    let dir = at.parent().expect("a record path has a parent");
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    let body = serde_json::to_vec(&KeyboardSet {
        at: crate::store::now_rfc3339(),
    })
    .map_err(RecordError::Unwritable)?;
    std::fs::write(&at, body).map_err(io(&at))
}

/// Did smix connect the hardware keyboard of `id`, and not disconnect it
/// since?
///
/// # Errors
///
/// The record exists and could not be read or understood: that is not
/// read as "smix did not connect it".
pub fn set_through_smix(machine: &Path, id: &str) -> Result<bool, String> {
    let at = path(machine, id).map_err(|e| e.to_string())?;
    match std::fs::read(&at) {
        Ok(b) => serde_json::from_slice::<KeyboardSet>(&b)
            .map(|_| true)
            .map_err(|e| format!("{} is not a keyboard record: {e}", at.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", at.display())),
    }
}

/// Is any simulator's hardware keyboard on record as connected through
/// smix? A machine with none has no key to route by a keyboard's state.
///
/// # Errors
///
/// The records exist and could not be listed.
pub fn any_set(machine: &Path) -> Result<bool, String> {
    let dir = machine.join("hardware-keyboard");
    match std::fs::read_dir(&dir) {
        Ok(mut entries) => Ok(entries.next().is_some()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", dir.display())),
    }
}

/// Forget that smix connected the keyboard of `id`: it was disconnected
/// through smix, or the simulator is gone.
///
/// # Errors
///
/// The record exists and could not be removed.
pub fn forget_set(machine: &Path, id: &str) -> Result<(), RecordError> {
    let at = path(machine, id)?;
    match std::fs::remove_file(&at) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => {
            Err(RecordError::Io { path: at, source })
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyboard_is_set_from_on_until_off() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(set_through_smix(dir.path(), "U-1"), Ok(false));
        record_set(dir.path(), "U-1").unwrap();
        assert_eq!(set_through_smix(dir.path(), "U-1"), Ok(true));
        assert_eq!(set_through_smix(dir.path(), "U-2"), Ok(false));
        record_set(dir.path(), "U-1").unwrap();
        assert_eq!(set_through_smix(dir.path(), "U-1"), Ok(true));
        forget_set(dir.path(), "U-1").unwrap();
        assert_eq!(set_through_smix(dir.path(), "U-1"), Ok(false));
    }

    #[test]
    fn a_machine_knows_whether_any_keyboard_is_set() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(any_set(dir.path()), Ok(false), "no record directory");
        record_set(dir.path(), "U-1").unwrap();
        record_set(dir.path(), "U-2").unwrap();
        assert_eq!(any_set(dir.path()), Ok(true));
        forget_set(dir.path(), "U-1").unwrap();
        assert_eq!(any_set(dir.path()), Ok(true), "one is still set");
        forget_set(dir.path(), "U-2").unwrap();
        assert_eq!(any_set(dir.path()), Ok(false), "an empty directory");
        forget_set(dir.path(), "U-1").unwrap();
    }

    #[test]
    fn it_is_kept_under_the_machine_directory_by_the_simulator_s_id() {
        let dir = tempfile::tempdir().unwrap();
        record_set(dir.path(), "U-1").unwrap();
        assert!(dir.path().join("hardware-keyboard").join("U-1").is_file());
    }

    #[test]
    fn a_record_that_cannot_be_read_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("hardware-keyboard")).unwrap();
        std::fs::write(
            dir.path().join("hardware-keyboard").join("U-2"),
            b"{not json",
        )
        .unwrap();
        let err = set_through_smix(dir.path(), "U-2").unwrap_err();
        assert!(err.contains("not a keyboard record"), "{err}");
    }

    #[test]
    fn an_id_that_is_a_path_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["", "..", "a/b"] {
            assert!(record_set(dir.path(), bad).is_err(), "{bad:?}");
            assert!(set_through_smix(dir.path(), bad).is_err(), "{bad:?}");
        }
    }
}
