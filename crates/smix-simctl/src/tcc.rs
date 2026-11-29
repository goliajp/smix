//! What a simulator's privacy database says of one app and one service:
//! the record `simctl privacy` writes and an app reads when it asks.
//!
//! `TCC.db` in the device's data directory, read with `sqlite3` in
//! read-only mode. Measured on an iOS 27 simulator: a grant writes
//! `auth_value` 2, a revoke 0, and a reset deletes the row, each readable
//! at once.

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

/// The TCC service a permission is kept under; `None` for one iOS keeps
/// elsewhere (location in locationd, notifications in SpringBoard).
#[must_use]
pub fn service(p: SimctlPermission) -> Option<&'static str> {
    Some(match p {
        SimctlPermission::Camera => "kTCCServiceCamera",
        SimctlPermission::Microphone => "kTCCServiceMicrophone",
        SimctlPermission::Photos => "kTCCServicePhotos",
        SimctlPermission::Contacts | SimctlPermission::AddressBook => "kTCCServiceAddressBook",
        SimctlPermission::Calendar => "kTCCServiceCalendar",
        SimctlPermission::Reminders => "kTCCServiceReminders",
        SimctlPermission::Media => "kTCCServiceMediaLibrary",
        SimctlPermission::Motion => "kTCCServiceMotion",
        SimctlPermission::Bluetooth => "kTCCServiceBluetoothAlways",
        SimctlPermission::HomeKit => "kTCCServiceWillow",
        _ => return None,
    })
}

fn grant_of(auth_value: &str) -> Grant {
    match auth_value.trim() {
        "" => Grant::NotAsked,
        "2" => Grant::Allowed,
        "3" => Grant::Limited,
        _ => Grant::Denied,
    }
}

/// What `udid`'s privacy database says of `bundle` and `p`; `Ok(None)` when
/// iOS keeps `p` somewhere else.
///
/// # Errors
///
/// A bundle id that is not one, no data directory, or `sqlite3` failing.
pub fn grant(udid: &str, bundle: &str, p: SimctlPermission) -> Result<Option<Grant>, String> {
    let Some(service) = service(p) else {
        return Ok(None);
    };
    if bundle.is_empty()
        || !bundle
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return Err(format!("{bundle:?} is not a bundle id"));
    }
    let db = crate::poster_store::data_dir(udid)
        .ok_or("no HOME to find the simulator's data in")?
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
        .map_err(|e| format!("sqlite3: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "sqlite3 on {}: {}",
            db.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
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
    fn a_bundle_id_with_a_quote_is_refused() {
        assert!(
            grant("U", "a'b", SimctlPermission::Camera)
                .unwrap_err()
                .contains("not a bundle id")
        );
    }
}
