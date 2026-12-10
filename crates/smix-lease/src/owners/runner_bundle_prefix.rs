//! The prefix a physical iPhone's runner bundle ids are signed under, as
//! the caller set it: one file per device, `runner-bundle-prefix/<device
//! id>`, holding the prefix and nothing else.
//!
//! A setting the caller made on this machine, so it lives under the
//! machine directory and never in a checkout. Not a field of the device's
//! registry row: every smix installed on the machine reads that row, and
//! one that has no name for a field would write the row back without it.

use std::path::{Path, PathBuf};

use crate::store::{LeaseError, check_device_id};

/// Why the prefix kept for a device could not be named, written, read or
/// removed.
#[derive(Debug, thiserror::Error)]
pub enum PrefixError {
    /// The device id cannot be a file name, by the ledger's rule.
    #[error("{0}")]
    BadId(LeaseError),
    /// The device id is `.` or `..`, which the ledger takes and a file
    /// named by the id alone cannot be.
    #[error("{id:?} cannot name a device's file")]
    DotId {
        /// The id asked for.
        id: String,
    },
    /// The value to keep is not a bundle id prefix.
    #[error("{prefix:?} is not a bundle id prefix, and is not written to {}", at.display())]
    NotAPrefix {
        /// The value given.
        prefix: String,
        /// The file it would have been written to.
        at: PathBuf,
    },
    /// The file or its directory could not be read, written or removed.
    #[error("{}: {source}", at.display())]
    Io {
        /// The file or directory.
        at: PathBuf,
        /// What the system said.
        source: std::io::Error,
    },
    /// The file is there and does not hold a prefix.
    #[error("{}", not_one(at, id, held.as_deref()))]
    NotHeld {
        /// The file.
        at: PathBuf,
        /// The device it is kept for.
        id: String,
        /// What it holds; `None` when it is not text.
        held: Option<String>,
    },
    /// The file is there after it was removed.
    #[error("{} is still there after it was removed", at.display())]
    StillThere {
        /// The file.
        at: PathBuf,
    },
}

fn not_one(at: &Path, id: &str, held: Option<&str>) -> String {
    let held = match held {
        Some(held) => format!("it holds {held:?}"),
        None => "it is not text".to_string(),
    };
    format!(
        "{} does not hold a bundle id prefix ({held}). It is not taken for a device with \
         none: the runner would be signed under other ids than the caller set. Write the \
         prefix again with `smix sim register <ALIAS> --device {id} --kind physical-ios \
         --runner-bundle-prefix <PREFIX>`, or register the device again without the flag \
         to remove the file.",
        at.display()
    )
}

/// Whether `raw` may be a bundle id prefix: a reverse-DNS string of at
/// least two segments of ASCII letters, digits and hyphens, separated by
/// single dots. The value goes onto an xcodebuild command line as a build
/// setting and into two bundle ids.
#[must_use]
pub fn well_formed(raw: &str) -> bool {
    let segments: Vec<&str> = raw.split('.').collect();
    segments.len() >= 2
        && segments
            .iter()
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

/// Where the prefix of device `id` is kept under `machine`.
///
/// # Errors
///
/// `id` cannot be a file name, by the ledger's rule for a device id.
pub fn path(machine: &Path, id: &str) -> Result<PathBuf, PrefixError> {
    check_device_id(id).map_err(PrefixError::BadId)?;
    // the ledger appends `.json` to an id; this file is named by the id alone
    if id == "." || id == ".." {
        return Err(PrefixError::DotId { id: id.to_string() });
    }
    Ok(machine.join("runner-bundle-prefix").join(id))
}

/// Keep `prefix` as the one device `id`'s runner is signed under.
///
/// # Errors
///
/// `id` cannot be a file name, `prefix` is not a prefix, or the file
/// could not be written.
pub fn record(machine: &Path, id: &str, prefix: &str) -> Result<(), PrefixError> {
    let at = path(machine, id)?;
    if !well_formed(prefix) {
        return Err(PrefixError::NotAPrefix {
            prefix: prefix.to_string(),
            at,
        });
    }
    let dir = at.parent().expect("a record path has a parent");
    std::fs::create_dir_all(dir).map_err(|source| PrefixError::Io {
        at: dir.to_path_buf(),
        source,
    })?;
    std::fs::write(&at, prefix).map_err(|source| PrefixError::Io { at, source })
}

/// The prefix kept for device `id`; `None` when there is no file.
///
/// # Errors
///
/// The file is there and could not be read, or does not hold a prefix:
/// never read as a device with none.
pub fn recorded(machine: &Path, id: &str) -> Result<Option<String>, PrefixError> {
    let at = path(machine, id)?;
    let not_one = |held: Option<String>| PrefixError::NotHeld {
        at: at.clone(),
        id: id.to_string(),
        held,
    };
    match std::fs::read(&at) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(held) if well_formed(&held) => Ok(Some(held)),
            Ok(held) => Err(not_one(Some(held))),
            Err(_) => Err(not_one(None)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(PrefixError::Io { at, source }),
    }
}

/// Remove the prefix kept for device `id`, and look that the file is gone.
///
/// # Errors
///
/// The file could not be removed, or is there after it was.
pub fn forget(machine: &Path, id: &str) -> Result<(), PrefixError> {
    let at = path(machine, id)?;
    match std::fs::remove_file(&at) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => {
            return Err(PrefixError::Io { at, source });
        }
        _ => {}
    }
    match at.try_exists() {
        Ok(false) => Ok(()),
        Ok(true) => Err(PrefixError::StillThere { at }),
        Err(source) => Err(PrefixError::Io { at, source }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: &str = "00008999-000A11C0FFEE007E";

    #[test]
    fn a_prefix_is_kept_under_the_machine_directory_by_the_device_s_id_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("runner-bundle-prefix").join(PHONE);
        assert_eq!(path(dir.path(), PHONE).ok(), Some(file.clone()));
        assert_eq!(recorded(dir.path(), PHONE).ok(), Some(None));
        record(dir.path(), PHONE, "com.example.team").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"com.example.team");
        assert_eq!(
            recorded(dir.path(), PHONE).map_err(|e| e.to_string()),
            Ok(Some("com.example.team".to_string()))
        );
        assert_eq!(
            recorded(dir.path(), "00008999-000A11C0FFEE007F").ok(),
            Some(None)
        );

        record(dir.path(), PHONE, "com.example.other").unwrap();
        assert_eq!(
            recorded(dir.path(), PHONE).map_err(|e| e.to_string()),
            Ok(Some("com.example.other".to_string()))
        );
        let beside: Vec<_> = std::fs::read_dir(file.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(beside, [file.file_name().unwrap()]);

        forget(dir.path(), PHONE).unwrap();
        assert!(!file.exists());
        assert_eq!(recorded(dir.path(), PHONE).ok(), Some(None));
        forget(dir.path(), PHONE).expect("removing what is not there");
    }

    #[test]
    fn a_file_that_does_not_hold_a_prefix_is_an_error_that_names_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path(), PHONE).unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let bodies: [(&[u8], &str); 4] = [
            (b"", "it holds \"\""),
            (b"com.example.team\n", "it holds \"com.example.team\\n\""),
            (b"team", "it holds \"team\""),
            (b"com.\xff", "it is not text"),
        ];
        let mut refused = 0;
        for (body, held) in bodies {
            std::fs::write(&file, body).unwrap();
            let why = recorded(dir.path(), PHONE)
                .expect_err("not a prefix, and not none")
                .to_string();
            for part in [
                file.display().to_string(),
                "does not hold a bundle id prefix".to_string(),
                held.to_string(),
                format!("--device {PHONE} --kind physical-ios --runner-bundle-prefix <PREFIX>"),
            ] {
                assert!(why.contains(&part), "{part:?} missing from: {why}");
            }
            refused += 1;
        }
        assert_eq!(refused, 4);

        // a directory where the file would be is not a device with none
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        let why = recorded(dir.path(), PHONE)
            .expect_err("unreadable")
            .to_string();
        assert!(why.starts_with(&file.display().to_string()), "{why}");
        let why = forget(dir.path(), PHONE)
            .expect_err("not removed")
            .to_string();
        assert!(why.starts_with(&file.display().to_string()), "{why}");
        assert!(file.exists());
    }

    #[test]
    fn a_value_that_is_not_a_prefix_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let why = record(dir.path(), PHONE, "team")
            .expect_err("one segment")
            .to_string();
        assert!(why.contains("\"team\" is not a bundle id prefix"), "{why}");
        assert!(!dir.path().join("runner-bundle-prefix").exists());
    }

    #[test]
    fn an_id_that_is_a_path_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut refused = 0;
        for bad in ["", "..", "a/b", "a b"] {
            assert!(path(dir.path(), bad).is_err(), "{bad:?}");
            assert!(
                record(dir.path(), bad, "com.example.team").is_err(),
                "{bad:?}"
            );
            assert!(recorded(dir.path(), bad).is_err(), "{bad:?}");
            assert!(forget(dir.path(), bad).is_err(), "{bad:?}");
            refused += 1;
        }
        assert_eq!(refused, 4);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
