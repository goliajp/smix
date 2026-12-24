//! `smix sim boot --unlock-pin`: an emulator with a lock-screen
//! credential answers `booted` only once its user is unlocked.
//!
//! The credential is the AVD's own, so it comes from whoever boots it —
//! the flag, or `SMIX_UNLOCK_PIN` as the default — and is never written
//! to the ledger or anywhere else.

use crate::CliError;
use crate::not_for_this_kind::Typed;
use smix_simctl::registry::DeviceKind;

pub(crate) const ENV: &str = "SMIX_UNLOCK_PIN";

/// The credential to enter: the flag, else the environment's default.
/// Refused when it cannot be typed as given, or when the flag names a
/// device that has no lock screen to enter it on.
pub(crate) fn credential(
    device: &str,
    kind: DeviceKind,
    flag: Option<String>,
) -> Result<Option<String>, CliError> {
    if flag.is_some() && kind != DeviceKind::Emulator {
        return Err(CliError::not_for_this_kind(
            Typed::BootUnlockPin,
            format!(
                "{device} is not an Android emulator, so there is no lock screen for \
                 --unlock-pin to unlock. Boot it without the flag."
            ),
        ));
    }
    let given = flag.or_else(|| std::env::var(ENV).ok().filter(|v| !v.is_empty()));
    match given {
        // the caller's own flag or environment variable
        Some(c) if !smix_adb::typeable_credential(&c) => Err(CliError::said(
            smix_error::Cause::Flow,
            format!(
                "the unlock credential (--unlock-pin or {ENV}) must be 1–16 printable ASCII \
                 characters; what was given is not, and is not shown here"
            ),
        )),
        given => Ok(given),
    }
}

/// Leaves `serial` unlocked — its user unlocked and its lock screen gone —
/// entering `credential` if it is locked behind one.
pub(crate) async fn leave_unlocked(
    serial: &str,
    credential: Option<&str>,
) -> Result<(), smix_adb::UnlockError> {
    match smix_adb::AdbClient::new()
        .unlock_user(serial, credential)
        .await
    {
        Ok(smix_adb::Unlock::Entered) => {
            eprintln!("unlocked: {serial} (its credential was entered)");
            Ok(())
        }
        Ok(smix_adb::Unlock::Dismissed) => {
            eprintln!(
                "unlocked: {serial} (its lock screen, which has no credential, was dismissed)"
            );
            Ok(())
        }
        Ok(smix_adb::Unlock::WasNotLocked) => Ok(()),
        Ok(smix_adb::Unlock::Unknown) => {
            eprintln!(
                "note: {serial} did not say whether it is locked (`dumpsys user` / \
                 `dumpsys window`); nothing was entered"
            );
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// `said` for a lock screen left in the way, judged by what `e` is.
pub(crate) fn still_locked(e: &smix_adb::UnlockError, said: String) -> CliError {
    use smix_adb::UnlockError as E;
    match e {
        // the device is locked and stays so, as a simulator that is
        // locked is the device's
        E::NeedsCredential { .. }
        | E::NeedsCredentialAgain { .. }
        | E::Pattern { .. }
        | E::NoBouncer { .. }
        | E::StillLocked { .. }
        | E::CredentialUnread { .. }
        | E::StillUnlocking { .. }
        | E::DidNotUnlockItself { .. }
        | E::LockScreenStayed { .. } => CliError::said(smix_error::Cause::Device, said),
        E::Typing { .. } => CliError::unjudged(
            "a typed reason from adb for the input command that exited non-zero",
            said,
        ),
        E::Adb(e) => CliError::adb_said(e, said),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_is_refused_where_there_is_no_lock_screen_and_bad_input_is_not_echoed() {
        let refused = credential("sim-a", DeviceKind::Simulator, Some("1357".into()));
        let CliError::NotForThisKind(refused) = refused.unwrap_err() else {
            panic!("a flag for another kind of device is the command line's fault");
        };
        assert_eq!(refused.typed, Typed::BootUnlockPin);
        assert!(refused.why.contains("not an Android emulator"));
        assert_eq!(
            credential("emulator-6554", DeviceKind::Emulator, Some("1357".into())).unwrap(),
            Some("1357".into())
        );
        let bad = credential("emulator-6554", DeviceKind::Emulator, Some("13\t57".into()));
        let bad = bad.unwrap_err();
        assert_eq!(bad.whose(), smix_error::Cause::Flow);
        let why = bad.to_string();
        assert!(why.contains("1–16 printable ASCII"), "{why}");
        assert!(!why.contains("13\t57"), "{why}");
    }
}
