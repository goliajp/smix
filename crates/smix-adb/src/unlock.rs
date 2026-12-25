//! Entering the lock-screen credential of an emulator that booted locked.
//!
//! With a PIN, pattern or password set, the user stays locked after a
//! boot until the credential is entered, and no app that is not
//! direct-boot aware can start. Once it has been entered the user stays
//! unlocked, but the lock screen comes back whenever the screen goes off,
//! and an app launched under it is not on screen. So the device is
//! unlocked only when both are true: the user is unlocked and the lock
//! screen is gone. The credential is typed on the bouncer, which needs no
//! window on the host: wake, dismiss the keyguard, type, Enter.

use std::time::{Duration, Instant};

use thiserror::Error;

use crate::{AdbClient, AdbError, UserState, user_is_locked, user_state};

/// How long a device without a credential takes to unlock itself after
/// `sys.boot_completed`, at most.
const UNLOCKS_ITSELF_WITHIN: Duration = Duration::from_secs(30);
/// How long the bouncer takes to come up. Characters typed before it is
/// up go nowhere, which is what happened when the credential was typed
/// right after a boot.
const BOUNCER_UP_WITHIN: Duration = Duration::from_secs(20);
/// How long the user state takes to turn and the lock screen to leave
/// after Enter on the bouncer. The lock screen leaves up to 3 s after
/// the user state turns.
const ENTRY_TAKES_HOLD_WITHIN: Duration = Duration::from_secs(12);
/// How long a lock screen seen over an unlocked user is given to leave
/// before its credential is asked for: the 3 s it takes after the credential
/// was entered, and room for the reads. One that came back stays, so only a
/// refusal comes this much later.
const LOCK_SCREEN_LEAVES_WITHIN: Duration = Duration::from_secs(5);
/// How long a lock screen without a credential takes to leave once
/// dismissed.
const DISMISSED_WITHIN: Duration = Duration::from_secs(8);
/// Where the bouncer is read: system UI's own state, which a running smix
/// runner does not stand in the way of. A `uiautomator dump` did, and
/// was killed whenever the runner held the device's UI automation.
const BOUNCER_READ: &str =
    "dumpsys activity service com.android.systemui | grep -F 'isBouncerShowing()'; true";

/// The first `CredentialType:` line of `dumpsys lock_settings`, trimmed. The
/// dump goes over the users by number and `dumpsys user` over the started
/// ones, so the first of each is the same user, 0.
pub(crate) fn credential_line(dumpsys_lock_settings: &str) -> Option<&str> {
    dumpsys_lock_settings
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("CredentialType:"))
}

/// `CredentialType: PIN` in `dumpsys lock_settings`; `NONE` without one.
/// Android 11 to 13 write `Pin` and `None`; Android 10 has no such line.
#[must_use]
pub fn credential_type(dumpsys_lock_settings: &str) -> Option<&str> {
    credential_line(dumpsys_lock_settings)?
        .strip_prefix("CredentialType:")
        .map(str::trim)
}

/// Whether a lock-screen credential is set, from `dumpsys lock_settings`.
/// `None` when the dump has no `CredentialType:` line or a word on it that
/// is not one of Android's four.
#[must_use]
pub fn credential_is_set(dumpsys_lock_settings: &str) -> Option<bool> {
    match credential_type(dumpsys_lock_settings)?
        .to_ascii_uppercase()
        .as_str()
    {
        "NONE" => Some(false),
        "PATTERN" | "PIN" | "PASSWORD" => Some(true),
        _ => None,
    }
}

/// `isKeyguardShowing=true` in `dumpsys window`.
#[must_use]
pub fn keyguard_showing(dumpsys_window: &str) -> Option<bool> {
    dumpsys_window
        .lines()
        .find_map(|l| l.trim().strip_prefix("isKeyguardShowing="))
        .and_then(|v| match v.trim() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
}

/// Types each line it reads, up to an empty one: the credential comes on
/// the script's standard input and stands in no argument list on the host.
/// `input` gets an input of its own, or it could read the lines after it.
const TYPE_LINES: &str =
    "while IFS= read -r t && [ -n \"$t\" ]; do input text \"$t\" </dev/null || exit $?; done";

/// Whether `credential` can be typed as it is: 1–16 printable ASCII
/// characters, the space included, which is what a lock-screen password
/// may hold.
#[must_use]
pub fn typeable_credential(credential: &str) -> bool {
    (1..=16).contains(&credential.len())
        && credential.chars().all(|c| c == ' ' || c.is_ascii_graphic())
}

/// `credential` as the lines [`TYPE_LINES`] reads. `input text` types a
/// space for `%s`, so the two characters go in different lines.
fn lines_to_type(credential: &str) -> String {
    format!("{}\n\n", credential.replace("%s", "%\ns"))
}

/// What [`AdbClient::unlock_user`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unlock {
    /// The user was unlocked and the lock screen gone already, or both came
    /// about with nothing typed here: the user unlocked itself having no
    /// credential, the credential was entered on the device, or the device
    /// did not say whether it has one.
    WasNotLocked,
    /// The credential was entered: the user is unlocked and the lock
    /// screen gone.
    Entered,
    /// The lock screen had no credential behind it and was dismissed.
    Dismissed,
    /// `dumpsys user` or `dumpsys window` did not say.
    Unknown,
}

/// Why the user is still locked. Never carries the credential.
#[derive(Debug, Error)]
pub enum UnlockError {
    #[error(
        "{serial} is locked: its {credential} has not been entered since it booted, and no \
         app that is not direct-boot aware can start until it is. Give it with \
         --unlock-pin <pin> or SMIX_UNLOCK_PIN"
    )]
    NeedsCredential { serial: String, credential: String },
    #[error(
        "{serial} shows its lock screen again (it was unlocked once since it booted), and \
         an app launched under it is not on screen. Give its {credential} with \
         --unlock-pin <pin> or SMIX_UNLOCK_PIN"
    )]
    NeedsCredentialAgain { serial: String, credential: String },
    #[error(
        "{serial} is locked by a pattern, which smix cannot enter; a PIN or a password \
         of printable ASCII characters can be"
    )]
    Pattern { serial: String },
    #[error(
        "{serial} is locked and its bouncer did not come up within {} s of waking it and \
         dismissing the keyguard",
        .after.as_secs()
    )]
    NoBouncer { serial: String, after: Duration },
    #[error(
        "{serial} is still locked {} s after its credential was entered — is it the \
         device's {credential}?",
        .after.as_secs()
    )]
    StillLocked {
        serial: String,
        credential: String,
        after: Duration,
    },
    #[error(
        "{serial} {seen}, and whether it has a PIN, pattern or password was not read: \
         `dumpsys lock_settings` names none of them and not their absence. {pin}"
    )]
    CredentialUnread {
        serial: String,
        /// What keeps it from being unlocked.
        seen: &'static str,
        /// What became of the PIN given, or that none was.
        pin: &'static str,
    },
    #[error(
        "{serial}'s user was still being unlocked (RUNNING_UNLOCKING) {} s later, which \
         waits for no credential",
        .after.as_secs()
    )]
    StillUnlocking { serial: String, after: Duration },
    #[error("{serial} has no credential and stayed locked for {} s", .after.as_secs())]
    DidNotUnlockItself { serial: String, after: Duration },
    #[error(
        "{serial} has no credential and its lock screen was still showing {} s after it \
         was dismissed",
        .after.as_secs()
    )]
    LockScreenStayed { serial: String, after: Duration },
    #[error("{serial}: typing the credential failed (adb exited {code})")]
    Typing { serial: String, code: i32 },
    #[error(transparent)]
    Adb(#[from] AdbError),
}

/// [`UnlockError::CredentialUnread`]'s word on the PIN, by what was done
/// with it.
const NO_PIN_GIVEN: &str = "If it has a PIN or a password, give it with --unlock-pin <pin> or \
     SMIX_UNLOCK_PIN; if it has none, run the command again once it has finished starting";
const PIN_NOT_TYPED: &str = "The PIN or password given was not typed, because nothing asked for \
     it: the lock screen's bouncer did not come up. Run the command again once the device has \
     finished starting";
const PIN_TYPED: &str = "The PIN or password given was typed on its bouncer and did not unlock \
     it: it may not be the device's, or the device may have a pattern, which smix cannot enter";

/// `PIN` stays `PIN`; `PASSWORD` reads `password`.
fn spoken(kind: &str) -> String {
    if kind == "PIN" {
        kind.to_string()
    } else {
        kind.to_ascii_lowercase().replace('_', " ")
    }
}

/// `isBouncerShowing(): true` in system UI's dump, from its
/// `StatusBarKeyguardViewManager` section.
#[must_use]
pub fn bouncer_showing(systemui_dump: &str) -> Option<bool> {
    systemui_dump
        .lines()
        .find_map(|l| l.trim().strip_prefix("isBouncerShowing():"))
        .and_then(|v| match v.trim() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
}

/// What raising the bouncer came to.
enum Bouncer {
    Up,
    /// The user is unlocked and the lock screen gone; nothing was typed.
    DeviceOpen,
    NotUp,
}

fn credential_unread(serial: &str, user_locked: bool, pin: &'static str) -> UnlockError {
    UnlockError::CredentialUnread {
        serial: serial.to_string(),
        seen: if user_locked {
            "has a user that is not unlocked yet"
        } else {
            "shows its lock screen"
        },
        pin,
    }
}

impl AdbClient {
    /// Leaves `serial` unlocked — its user unlocked and its lock screen
    /// gone — entering `credential` on the bouncer when it has one.
    ///
    /// # Errors
    ///
    /// [`UnlockError::NeedsCredential`] / [`UnlockError::NeedsCredentialAgain`]
    /// when it is locked behind a credential and none was given;
    /// [`UnlockError::CredentialUnread`] when the device did not say whether
    /// it has one and stayed locked, whether or not one was given;
    /// [`UnlockError::StillLocked`] when the one given did not unlock it.
    pub async fn unlock_user(
        &self,
        serial: &str,
        credential: Option<&str>,
    ) -> Result<Unlock, UnlockError> {
        let state = user_state(&self.shell(serial, &["dumpsys", "user"]).await?);
        let user_locked = match state {
            None | Some(UserState::Booting) => return Ok(Unlock::Unknown),
            Some(UserState::Unlocked) => false,
            Some(UserState::Locked) => true,
            Some(UserState::Unlocking) => {
                if !self.unlocked_within(serial, UNLOCKS_ITSELF_WITHIN).await? {
                    return Err(UnlockError::StillUnlocking {
                        serial: serial.to_string(),
                        after: UNLOCKS_ITSELF_WITHIN,
                    });
                }
                false
            }
        };
        // a `dumpsys window` without the line leaves the user's state to decide, as
        // it did before the lock screen was read
        match (user_locked, self.keyguard_showing(serial).await?) {
            (false, Some(false)) => return Ok(Unlock::WasNotLocked),
            (false, None) => return Ok(Unlock::Unknown),
            _ => {}
        }
        let settings = self.shell(serial, &["dumpsys", "lock_settings"]).await?;
        let set = credential_is_set(&settings);
        let kind = match credential_type(&settings) {
            Some(kind) if set.is_some() => kind.to_ascii_uppercase(),
            _ => "credential".to_string(),
        };
        let serial_s = || serial.to_string();
        // the lock screen may only be on its way out; where the credential can
        // be typed at once, that is not waited for
        let leaves_within = match state {
            Some(UserState::Unlocking) => Some(ENTRY_TAKES_HOLD_WITHIN),
            Some(UserState::Unlocked) if credential.is_none() || kind == "PATTERN" => {
                Some(LOCK_SCREEN_LEAVES_WITHIN)
            }
            _ => None,
        };
        match kind.as_str() {
            "NONE" => {
                if user_locked && !self.unlocked_within(serial, UNLOCKS_ITSELF_WITHIN).await? {
                    return Err(UnlockError::DidNotUnlockItself {
                        serial: serial_s(),
                        after: UNLOCKS_ITSELF_WITHIN,
                    });
                }
                if self.keyguard_showing(serial).await? != Some(true) {
                    return Ok(Unlock::WasNotLocked);
                }
                self.shell(serial, &["input", "keyevent", "KEYCODE_WAKEUP"])
                    .await?;
                self.shell(serial, &["wm", "dismiss-keyguard"]).await?;
                return if self.open_within(serial, DISMISSED_WITHIN).await? {
                    Ok(Unlock::Dismissed)
                } else {
                    Err(UnlockError::LockScreenStayed {
                        serial: serial_s(),
                        after: DISMISSED_WITHIN,
                    })
                };
            }
            _ => {
                if let Some(within) = leaves_within
                    && self.open_within(serial, within).await?
                {
                    return Ok(Unlock::WasNotLocked);
                }
            }
        }
        if kind == "PATTERN" {
            return Err(UnlockError::Pattern { serial: serial_s() });
        }
        let Some(credential) = credential else {
            return Err(if set.is_none() {
                credential_unread(serial, user_locked, NO_PIN_GIVEN)
            } else if user_locked {
                UnlockError::NeedsCredential {
                    serial: serial_s(),
                    credential: spoken(&kind),
                }
            } else {
                UnlockError::NeedsCredentialAgain {
                    serial: serial_s(),
                    credential: spoken(&kind),
                }
            });
        };
        match (self.raise_bouncer(serial, set.is_some()).await?, set) {
            (Bouncer::Up, _) => {}
            (Bouncer::DeviceOpen, _) => return Ok(Unlock::WasNotLocked),
            (Bouncer::NotUp, None) => {
                let user_locked = self.user_locked(serial).await? != Some(false);
                return Err(credential_unread(serial, user_locked, PIN_NOT_TYPED));
            }
            (Bouncer::NotUp, Some(_)) => {
                return Err(UnlockError::NoBouncer {
                    serial: serial_s(),
                    after: BOUNCER_UP_WITHIN,
                });
            }
        }
        // what `input` says when it fails can quote what it was given
        self.shell_fed(serial, TYPE_LINES, lines_to_type(credential).as_bytes())
            .await
            .map_err(|e| UnlockError::Typing {
                serial: serial_s(),
                code: match e {
                    AdbError::NonZeroExit { code, .. } | AdbError::Starting { code, .. } => code,
                    _ => -1,
                },
            })?;
        self.shell(serial, &["input", "keyevent", "KEYCODE_ENTER"])
            .await?;
        if self.open_within(serial, ENTRY_TAKES_HOLD_WITHIN).await? {
            return Ok(Unlock::Entered);
        }
        if set.is_none() {
            let user_locked = self.user_locked(serial).await? != Some(false);
            return Err(credential_unread(serial, user_locked, PIN_TYPED));
        }
        Err(UnlockError::StillLocked {
            serial: serial_s(),
            credential: spoken(&kind),
            after: ENTRY_TAKES_HOLD_WITHIN,
        })
    }

    /// Wakes the device and dismisses the keyguard until the bouncer's
    /// entry field is on screen, or the device is open. A device that names
    /// its credential (`credential_named`) is read for that only once the
    /// time is up; one that does not may have none and open by itself.
    async fn raise_bouncer(
        &self,
        serial: &str,
        credential_named: bool,
    ) -> Result<Bouncer, UnlockError> {
        let deadline = Instant::now() + BOUNCER_UP_WITHIN;
        loop {
            let looked = Instant::now();
            self.shell(serial, &["input", "keyevent", "KEYCODE_WAKEUP"])
                .await?;
            self.shell(serial, &["wm", "dismiss-keyguard"]).await?;
            if bouncer_showing(&self.shell(serial, &[BOUNCER_READ]).await?) == Some(true) {
                return Ok(Bouncer::Up);
            }
            let last = looked >= deadline;
            if (last || !credential_named) && self.is_open(serial).await? {
                return Ok(Bouncer::DeviceOpen);
            }
            if last {
                return Ok(Bouncer::NotUp);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    async fn user_locked(&self, serial: &str) -> Result<Option<bool>, AdbError> {
        Ok(user_is_locked(
            &self.shell(serial, &["dumpsys", "user"]).await?,
        ))
    }

    /// Whether Android reports that the keyguard is showing.
    pub async fn keyguard_showing(&self, serial: &str) -> Result<Option<bool>, AdbError> {
        Ok(keyguard_showing(
            &self.shell(serial, &["dumpsys", "window"]).await?,
        ))
    }

    /// Whether the user is unlocked and the lock screen not showing.
    async fn is_open(&self, serial: &str) -> Result<bool, AdbError> {
        Ok(self.user_locked(serial).await? == Some(false)
            && self.keyguard_showing(serial).await? != Some(true))
    }

    /// [`Self::is_open`] within `within`.
    async fn open_within(&self, serial: &str, within: Duration) -> Result<bool, AdbError> {
        let deadline = Instant::now() + within;
        loop {
            let looked = Instant::now();
            if self.is_open(serial).await? {
                return Ok(true);
            }
            if looked >= deadline {
                return Ok(false);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    async fn unlocked_within(&self, serial: &str, within: Duration) -> Result<bool, AdbError> {
        let deadline = Instant::now() + within;
        loop {
            let looked = Instant::now();
            if self.user_locked(serial).await? == Some(false) {
                return Ok(true);
            }
            if looked >= deadline {
                return Ok(false);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_credential_type_is_read_and_only_plain_credentials_are_typed() {
        // `dumpsys lock_settings` on an API 36 emulator, the PIN set
        let set = "User State:\n  User 0\n    CredentialType: PIN\n    Quality: 0\n";
        assert_eq!(credential_type(set), Some("PIN"));
        assert_eq!(credential_type("User State:\n  User 0\n"), None);
        assert_eq!(credential_is_set(set), Some(true));
        assert_eq!(credential_is_set("User State:\n  User 0\n"), None);
        // as Android's source writes them: 14 and later, then 11 to 13
        for (word, is_set) in [
            ("NONE", Some(false)),
            ("PATTERN", Some(true)),
            ("PASSWORD", Some(true)),
            ("UNKNOWN_7", None),
            ("None", Some(false)),
            ("Pattern", Some(true)),
            ("Pin", Some(true)),
            ("Password", Some(true)),
            ("Unknown 7", None),
        ] {
            let dump = format!("User State:\n  User 0\n    CredentialType: {word}\n");
            assert_eq!(credential_is_set(&dump), is_set, "{word}");
        }
        assert!(typeable_credential("1357"));
        assert!(typeable_credential("abc123"));
        for typed in ["12 34", "1;reboot", "$(id)", "it's \"a\" \\ %s"] {
            assert!(typeable_credential(typed), "{typed:?}");
        }
        for refused in ["", "12345678901234567", "12\n34", "a\tb", "pässwort"] {
            assert!(!typeable_credential(refused), "{refused:?}");
        }
    }

    #[test]
    fn the_bouncer_is_read_from_system_ui() {
        // what BOUNCER_READ prints on the API 36.1 emulator, the PIN pad up
        // after `wm dismiss-keyguard`, then after the PIN went in
        assert_eq!(
            bouncer_showing("      isBouncerShowing(): true\n"),
            Some(true)
        );
        assert_eq!(
            bouncer_showing("      isBouncerShowing(): false\n"),
            Some(false)
        );
        assert_eq!(bouncer_showing(""), None);
        assert_eq!(spoken("PIN"), "PIN");
        assert_eq!(spoken("PASSWORD"), "password");
    }

    #[test]
    fn the_lock_screen_is_read_from_dumpsys_window() {
        // `dumpsys window` on the API 36.1 emulator: its user RUNNING_UNLOCKED,
        // the lock screen back after the screen went off and on, then entered
        let shown = "    mKeyguardDrawComplete=false mWindowManagerDrawComplete=false\n    isKeyguardShowing=true\n";
        let gone = "    mKeyguardDrawComplete=true mWindowManagerDrawComplete=true\n    isKeyguardShowing=false\n";
        assert_eq!(keyguard_showing(shown), Some(true));
        assert_eq!(keyguard_showing(gone), Some(false));
        assert_eq!(keyguard_showing("    deviceHasKeyguard=true\n"), None);
    }
}
