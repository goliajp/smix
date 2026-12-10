//! Refuse to drive a device whose life smix does not answer for.
//!
//! A hook sees the commands a session types; it cannot see a script that
//! spawns the emulator binary or calls `simctl boot` itself. What every
//! such device has in common is that the ledger has no row for it: smix
//! did not boot it and nobody claimed it. So the check sits where smix
//! starts driving, and reads the ledger rather than the command line.

use smix_lease::store::{self, LeaseDir};

/// Why `device` may not be driven, or `None` when it may.
///
/// `device` is a simulator UDID or an emulator serial. A ledger that
/// cannot be read refuses too: saying yes there would make the fence as
/// good as absent on any machine whose ledger is broken.
pub fn refusal(ledger: &LeaseDir, device: &str) -> Option<String> {
    refused(ledger, device).map(String::from)
}

/// The refusal for a running device nothing here booted or claimed.
#[must_use]
pub fn unanswered_message(device: &str) -> String {
    format!(
        "{device} was not started by smix and nobody has claimed it, so smix \
         will not drive it. A device started outside smix (a bare `simctl \
         boot`, `emulator -avd`, a script spawning it) has no owner that will \
         unlock it, shut it down or know it is there.\n\
         Either have whoever started it stop it, then start it with \
         `smix sim boot --device {device}`, or take it on, with the reason, which is \
         written down:\n  \
         smix lease claim --device {device} --reason \"<why>\""
    )
}

/// Why [`check`] refused a device, each reason apart.
#[derive(Debug)]
pub enum Refused {
    /// This machine has no place for device ledgers.
    NoLedgerHome(String),
    /// The device's ledger is there and does not read.
    LedgerUnread(smix_lease::store::LeaseError),
    /// Nothing smix answers for started the device, and nobody claimed it.
    Unanswered {
        /// The device as the caller named it.
        device: String,
    },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NoLedgerHome(said) => f.write_str(said),
            Refused::LedgerUnread(e) => write!(f, "the device ledger could not be read: {e}"),
            Refused::Unanswered { device } => f.write_str(&unanswered_message(device)),
        }
    }
}

impl std::error::Error for Refused {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Refused::LedgerUnread(e) => Some(e),
            Refused::NoLedgerHome(_) | Refused::Unanswered { .. } => None,
        }
    }
}

impl From<Refused> for String {
    fn from(refused: Refused) -> Self {
        refused.to_string()
    }
}

/// [`refusal`], as the type it was built from.
pub fn refused(ledger: &LeaseDir, device: &str) -> Option<Refused> {
    let lease = match store::read(ledger, device) {
        Ok(lease) => lease,
        Err(e) => return Some(Refused::LedgerUnread(e)),
    };
    if smix_lease::may_drive(lease.as_ref()) {
        return None;
    }
    Some(Refused::Unanswered {
        device: device.to_string(),
    })
}

/// [`refusal`] against this machine's ledger.
pub fn check(device: &str) -> Result<(), Refused> {
    let ledger = crate::runner::machine_leases().map_err(Refused::NoLedgerHome)?;
    match refused(&ledger, device) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ledger() -> (tempfile::TempDir, LeaseDir) {
        let t = tempfile::tempdir().expect("tempdir");
        let d = LeaseDir::at(t.path().to_path_buf());
        (t, d)
    }

    #[test]
    fn a_device_with_no_ledger_is_refused_and_told_the_way_out() {
        let (_t, d) = ledger();
        let why = refusal(&d, "emulator-5560").expect("refused");
        assert!(
            why.contains("smix lease claim --device emulator-5560 --reason"),
            "{why}"
        );
        assert!(
            why.contains("smix sim boot --device emulator-5560"),
            "{why}"
        );
    }

    #[test]
    fn a_device_found_already_up_is_refused() {
        let (_t, d) = ledger();
        store::record_boot(&d, "emulator-5560", false).expect("record");
        assert!(refusal(&d, "emulator-5560").is_some());
    }

    #[test]
    fn a_device_smix_booted_or_someone_claimed_is_driven() {
        let (_t, d) = ledger();
        store::record_boot(&d, "emulator-5554", true).expect("record");
        assert_eq!(refusal(&d, "emulator-5554"), None);
        store::record_claim(&d, "emulator-5556", "taken on by hand").expect("claim");
        assert_eq!(refusal(&d, "emulator-5556"), None);
    }
}
