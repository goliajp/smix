//! What a simulator's privacy database says of one app and one service:
//! the record `simctl privacy` writes and an app reads when it asks.
//!
//! `TCC.db` in the device's data directory, read with `sqlite3` in
//! read-only mode. Measured on an iOS 27 simulator: a grant writes
//! `auth_value` 2, a revoke 0, and a reset deletes the row, each readable
//! at once.

use std::path::PathBuf;
use std::process::Command;

use crate::SimctlPermission;

/// A privacy decision as an app sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    /// The app may.
    Allowed,
    /// The app may not, and its request does not prompt again.
    Denied,
    /// Photos: some, chosen by the user.
    Limited,
    /// Never asked, or reset: the app's next request prompts.
    NotAsked,
}

impl Grant {
    /// How it is said.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Allowed => "granted",
            Self::Denied => "denied",
            Self::Limited => "limited",
            Self::NotAsked => "not asked",
        }
    }
}

/// Where a permission's decision is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// The privacy database, under this TCC service.
    Tcc(&'static str),
    /// locationd's own store.
    Locationd,
    /// SpringBoard's notification settings.
    SpringBoard,
    /// Nowhere this crate has a name for: no TCC service is mapped to it.
    Unmapped,
}

/// Where iOS keeps `p`.
#[must_use]
pub fn kept(p: SimctlPermission) -> Kept {
    match p {
        SimctlPermission::Camera => Kept::Tcc("kTCCServiceCamera"),
        SimctlPermission::Microphone => Kept::Tcc("kTCCServiceMicrophone"),
        SimctlPermission::Photos => Kept::Tcc("kTCCServicePhotos"),
        SimctlPermission::Contacts | SimctlPermission::AddressBook => {
            Kept::Tcc("kTCCServiceAddressBook")
        }
        SimctlPermission::Calendar => Kept::Tcc("kTCCServiceCalendar"),
        SimctlPermission::Reminders => Kept::Tcc("kTCCServiceReminders"),
        SimctlPermission::Media => Kept::Tcc("kTCCServiceMediaLibrary"),
        SimctlPermission::Motion => Kept::Tcc("kTCCServiceMotion"),
        SimctlPermission::Bluetooth => Kept::Tcc("kTCCServiceBluetoothAlways"),
        SimctlPermission::HomeKit => Kept::Tcc("kTCCServiceWillow"),
        SimctlPermission::Location | SimctlPermission::LocationAlways => Kept::Locationd,
        SimctlPermission::Notifications => Kept::SpringBoard,
        SimctlPermission::Health | SimctlPermission::Faceid => Kept::Unmapped,
    }
}

/// The TCC service a permission is kept under; `None` for one the privacy
/// database is not read for.
#[must_use]
pub fn service(p: SimctlPermission) -> Option<&'static str> {
    match kept(p) {
        Kept::Tcc(service) => Some(service),
        Kept::Locationd | Kept::SpringBoard | Kept::Unmapped => None,
    }
}

fn grant_of(auth_value: &str) -> Grant {
    match auth_value.trim() {
        "" => Grant::NotAsked,
        "2" => Grant::Allowed,
        "3" => Grant::Limited,
        _ => Grant::Denied,
    }
}

/// Why a simulator's privacy database was not read.
#[derive(Debug, thiserror::Error)]
pub enum TccError {
    /// The app was named with something that is not a bundle id.
    #[error("{bundle:?} is not a bundle id")]
    NotABundleId {
        /// What was given as the bundle id.
        bundle: String,
    },
    /// No home directory to find the simulator's data in.
    #[error("no HOME to find the simulator's data in")]
    NoHome,
    /// `sqlite3` could not be started.
    #[error("sqlite3: {0}")]
    Spawn(#[source] std::io::Error),
    /// `sqlite3` ended in failure on the database.
    #[error("sqlite3 on {}: {stderr}", db.display())]
    Sqlite {
        /// The database it was run on.
        db: PathBuf,
        /// What it wrote to stderr, trimmed.
        stderr: String,
    },
}

/// What `udid`'s privacy database says of `bundle` and `p`; `Ok(None)` when
/// the database is not read for `p`, which [`kept`] gives the reason for.
///
/// # Errors
///
/// A bundle id that is not one, no data directory, or `sqlite3` failing.
pub fn grant(udid: &str, bundle: &str, p: SimctlPermission) -> Result<Option<Grant>, TccError> {
    let Some(service) = service(p) else {
        return Ok(None);
    };
    if bundle.is_empty()
        || !bundle
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return Err(TccError::NotABundleId {
            bundle: bundle.to_string(),
        });
    }
    let db = crate::poster_store::data_dir(udid)
        .ok_or(TccError::NoHome)?
        .join("Library/TCC/TCC.db");
    if !db.exists() {
        // a device nothing has asked anything yet has no database
        return Ok(Some(Grant::NotAsked));
    }
    let out = Command::new("sqlite3")
        .arg("-readonly")
        .arg(format!("file:{}?mode=ro", db.display()))
        .arg(format!(
            "select auth_value from access where client = '{bundle}' and service = '{service}';"
        ))
        .output()
        .map_err(TccError::Spawn)?;
    if !out.status.success() {
        return Err(TccError::Sqlite {
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            db,
        });
    }
    Ok(Some(grant_of(&String::from_utf8_lossy(&out.stdout))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_values_read_as_an_app_sees_them() {
        assert_eq!(grant_of("2\n"), Grant::Allowed);
        assert_eq!(grant_of("0"), Grant::Denied);
        assert_eq!(grant_of("3"), Grant::Limited);
        assert_eq!(grant_of(""), Grant::NotAsked);
    }

    #[test]
    fn location_and_notifications_are_kept_elsewhere() {
        assert_eq!(service(SimctlPermission::Location), None);
        assert_eq!(service(SimctlPermission::Notifications), None);
        assert_eq!(service(SimctlPermission::Camera), Some("kTCCServiceCamera"));
    }

    #[test]
    fn a_permission_with_no_service_mapped_is_not_said_to_be_kept_elsewhere() {
        assert_eq!(kept(SimctlPermission::Faceid), Kept::Unmapped);
        assert_eq!(kept(SimctlPermission::Health), Kept::Unmapped);
        assert_eq!(kept(SimctlPermission::Location), Kept::Locationd);
        assert_eq!(kept(SimctlPermission::LocationAlways), Kept::Locationd);
        assert_eq!(kept(SimctlPermission::Notifications), Kept::SpringBoard);
        assert_eq!(service(SimctlPermission::Faceid), None);
    }

    #[test]
    fn a_bundle_id_with_a_quote_is_refused() {
        assert!(
            grant("U", "a'b", SimctlPermission::Camera)
                .unwrap_err()
                .to_string()
                .contains("not a bundle id")
        );
    }
}
