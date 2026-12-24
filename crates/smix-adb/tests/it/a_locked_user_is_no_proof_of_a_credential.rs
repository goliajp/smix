//! What `unlock_user` says of a user that is not unlocked yet: a credential
//! is said to be missing only where the device names one, and a user already
//! being unlocked is waited for.
#![cfg(unix)]

use smix_adb::{AdbClient, Unlock, UnlockError};

const LOCKED: &str = "RUNNING_LOCKED";
const UNLOCKING: &str = "RUNNING_UNLOCKING";

const NO_WORD: &str = "true";
const PIN: &str = "echo '    CredentialType: PIN'";

/// A stand-in for a device, by what its shell answers.
struct Device {
    /// the user's state until `locked_reads` reads were made of it;
    /// unlocked from then on
    first: &'static str,
    locked_reads: u32,
    /// `isKeyguardShowing`, as a shell test: `$shown` counts the reads made
    /// once the user is unlocked, `$dismissed` is set after the first
    /// `wm dismiss-keyguard`
    keyguard: &'static str,
    /// what `dumpsys lock_settings` runs
    lock_settings: String,
    bouncer: bool,
}

const NO_KEYGUARD: &str = "false";
const KEYGUARD_LEAVES_AFTER_FOUR_READS: &str = "[ $shown -le 4 ]";
const KEYGUARD_UNTIL_DISMISSED: &str = "[ -z \"$dismissed\" ]";
const KEYGUARD_STAYS: &str = "true";
const NEVER: u32 = 99_999;

impl Device {
    /// Unlocked from the third read on, with no lock screen.
    fn new(first: &'static str, lock_settings: &str) -> Self {
        Device {
            first,
            locked_reads: 2,
            keyguard: NO_KEYGUARD,
            lock_settings: lock_settings.to_string(),
            bouncer: false,
        }
    }

    /// What `unlock_user` ends in, and every shell line it sent.
    async fn unlock(&self, pin: Option<&str>) -> (Result<Unlock, UnlockError>, String) {
        let dir = tempfile::tempdir().unwrap();
        let adb = dir.path().join("adb");
        let Device {
            first,
            locked_reads,
            keyguard,
            lock_settings,
            bouncer,
        } = self;
        let script = format!(
            "#!/bin/sh\n[ \"$1 $2 $3\" = '-s handset shell' ] || exit 90\nshift 3\n\
             echo \"$*\" >> \"$0.sent\"\n\
             count() {{ grep -c \"$1\" \"$2\" 2>/dev/null; }}\n\
             reads=$(count '^dumpsys user$' \"$0.sent\")\n\
             case \"$*\" in\n\
             'dumpsys user') s={first}; [ $reads -gt {locked_reads} ] && s=RUNNING_UNLOCKED\n\
             echo \"  Started users state: [0=$s]\";;\n\
             'dumpsys window') [ $reads -gt {locked_reads} ] && echo s >> \"$0.shown\"\n\
             shown=$(count s \"$0.shown\"); shown=${{shown:-0}}\n\
             dismissed=$(grep 'wm dismiss-keyguard' \"$0.sent\")\n\
             if {keyguard}; then k=true; else k=false; fi; echo \"    isKeyguardShowing=$k\";;\n\
             'dumpsys lock_settings') {lock_settings};;\n\
             'dumpsys activity'*) echo '      isBouncerShowing(): {bouncer}';;\n\
             'while '*) cat > /dev/null;;\n\
             'input '*|'wm '*) ;;\n\
             *) exit 91;;\nesac\n"
        );
        // a child writes it: a file this process holds open for writing would
        // be held, until its exec, by a child another test's thread forks
        // meanwhile
        let wrote = std::process::Command::new("/bin/sh")
            .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
            .arg(&adb)
            .arg(&script)
            .status()
            .unwrap();
        assert!(wrote.success(), "{wrote}");
        let ended = AdbClient::with_binary(adb.to_str().unwrap())
            .unlock_user("handset", pin)
            .await;
        let sent = std::fs::read_to_string(dir.path().join("adb.sent")).unwrap();
        (ended, sent)
    }
}

async fn unlock(first: &'static str, lock_settings: &str) -> Result<Unlock, UnlockError> {
    Device::new(first, lock_settings).unlock(None).await.0
}

const TYPED: &str = "input text";

#[tokio::test]
async fn a_device_without_a_credential_unlocks_itself_in_either_spelling() {
    // Android 14 and later print `NONE`, 11 to 13 `None`
    for none in ["NONE", "None"] {
        let done = unlock(LOCKED, &format!("echo '    CredentialType: {none}'")).await;
        assert_eq!(done.expect(none), Unlock::WasNotLocked, "{none}");
    }
}

#[tokio::test]
async fn a_credential_the_device_names_is_asked_for() {
    for (kind, spoken) in [("PIN", "PIN"), ("Pin", "PIN"), ("Password", "password")] {
        let said = unlock(LOCKED, &format!("echo '    CredentialType: {kind}'"))
            .await
            .expect_err(kind)
            .to_string();
        assert!(
            said.contains(&format!(
                "its {spoken} has not been entered since it booted"
            )),
            "{said}"
        );
    }
    let pattern = unlock(LOCKED, "echo '    CredentialType: Pattern'").await;
    assert!(
        matches!(pattern, Err(UnlockError::Pattern { .. })),
        "{pattern:?}"
    );
}

#[tokio::test]
async fn a_credential_that_was_not_read_is_not_said_to_be_missing() {
    for unread in ["true", "echo '    CredentialType: UNKNOWN_7'"] {
        let said = unlock(LOCKED, unread).await.expect_err(unread).to_string();
        assert!(!said.contains("is locked"), "{said}");
        assert!(
            !said.contains("has not been entered since it booted, and"),
            "{said}"
        );
        assert!(
            said.contains("not unlocked yet") && said.contains("password was not read"),
            "{said}"
        );
    }
}

#[tokio::test]
async fn a_user_being_unlocked_is_waited_for_and_not_asked_for_its_pin() {
    let done = unlock(UNLOCKING, "echo '    CredentialType: PIN'").await;
    assert_eq!(done.expect("the PIN went in"), Unlock::WasNotLocked);
}

/// The lock screen leaves up to 3 s after the user is unlocked.
#[tokio::test]
async fn a_pin_just_entered_is_not_asked_for_while_its_lock_screen_leaves() {
    for pin in [None, Some("1357")] {
        let device = Device {
            keyguard: KEYGUARD_LEAVES_AFTER_FOUR_READS,
            ..Device::new(UNLOCKING, PIN)
        };
        let (done, sent) = device.unlock(pin).await;
        assert_eq!(done.expect("the PIN went in"), Unlock::WasNotLocked);
        assert!(!sent.contains(TYPED), "{sent}");
    }
}

#[tokio::test]
async fn a_lock_screen_that_stays_after_the_unlocking_asks_for_the_pin() {
    let device = Device {
        keyguard: KEYGUARD_STAYS,
        ..Device::new(UNLOCKING, PIN)
    };
    let (done, _) = device.unlock(None).await;
    assert!(
        matches!(done, Err(UnlockError::NeedsCredentialAgain { .. })),
        "{done:?}"
    );
}

/// An ordinary boot without a PIN: its lock screen does not leave by
/// itself, so it is dismissed without waiting for that.
#[tokio::test]
async fn a_lock_screen_without_a_credential_is_dismissed_at_once_after_the_unlocking() {
    let device = Device {
        keyguard: KEYGUARD_UNTIL_DISMISSED,
        ..Device::new(UNLOCKING, "echo '    CredentialType: NONE'")
    };
    let (done, sent) = device.unlock(None).await;
    assert_eq!(done.expect("no credential"), Unlock::Dismissed);
    let before = sent.split("wm dismiss-keyguard").next().unwrap();
    assert_eq!(before.matches("dumpsys window").count(), 2, "{sent}");
}

#[tokio::test]
async fn a_pin_given_to_a_device_that_names_no_credential_and_opens_is_not_typed() {
    // whether the lock screen dismissed had a credential was not read, so the
    // outcome does not say it had none
    for keyguard in [NO_KEYGUARD, KEYGUARD_UNTIL_DISMISSED] {
        let device = Device {
            keyguard,
            ..Device::new(LOCKED, NO_WORD)
        };
        let (done, sent) = device.unlock(Some("1357")).await;
        assert_eq!(done.expect("it opens"), Unlock::WasNotLocked, "{sent}");
        assert!(!sent.contains(TYPED), "{sent}");
    }
}

#[tokio::test]
async fn a_pin_given_to_a_device_that_names_no_credential_and_stays_shut_says_what_was_done() {
    for (bouncer, done_with_it) in [(false, "was not typed"), (true, "was typed")] {
        let device = Device {
            locked_reads: NEVER,
            keyguard: KEYGUARD_STAYS,
            bouncer,
            ..Device::new(LOCKED, NO_WORD)
        };
        let (ended, sent) = device.unlock(Some("1357")).await;
        let error = ended.expect_err("it stays shut");
        assert!(
            matches!(error, UnlockError::CredentialUnread { .. }),
            "{error:?}"
        );
        let said = error.to_string();
        assert!(!said.contains("handset is locked"), "{said}");
        assert!(!said.contains("its credential was entered"), "{said}");
        assert!(!said.contains("--unlock-pin"), "{said}");
        assert!(said.contains(&format!("given {done_with_it}")), "{said}");
        assert_eq!(sent.contains(TYPED), bouncer, "{sent}");
    }
}

/// Someone types the PIN on the device while its bouncer is waited for.
#[tokio::test]
async fn a_device_opened_by_hand_while_its_bouncer_is_waited_for_is_not_said_to_be_locked() {
    let device = Device {
        locked_reads: 1,
        ..Device::new(LOCKED, PIN)
    };
    let (done, sent) = device.unlock(Some("1357")).await;
    assert_eq!(done.expect("it is open"), Unlock::WasNotLocked);
    assert!(!sent.contains(TYPED), "{sent}");
}

/// A device whose user is unlocked at the first read.
fn unlocked(lock_settings: &str, keyguard: &'static str) -> Device {
    Device {
        locked_reads: 0,
        keyguard,
        ..Device::new(LOCKED, lock_settings)
    }
}

const PATTERN: &str = "echo '    CredentialType: PATTERN'";

#[tokio::test]
async fn a_lock_screen_leaving_over_an_unlocked_user_is_not_one_that_came_back() {
    for (lock_settings, pin) in [
        (PIN, None),
        (NO_WORD, None),
        (PATTERN, None),
        (PATTERN, Some("1357")),
    ] {
        let device = unlocked(lock_settings, KEYGUARD_LEAVES_AFTER_FOUR_READS);
        let (done, sent) = device.unlock(pin).await;
        assert_eq!(done.expect(lock_settings), Unlock::WasNotLocked, "{sent}");
        assert!(!sent.contains(TYPED), "{sent}");
    }
}

#[tokio::test]
async fn a_lock_screen_that_came_back_asks_for_its_credential() {
    let (pin, _) = unlocked(PIN, KEYGUARD_STAYS).unlock(None).await;
    assert!(
        matches!(pin, Err(UnlockError::NeedsCredentialAgain { .. })),
        "{pin:?}"
    );
    let (pattern, _) = unlocked(PATTERN, KEYGUARD_STAYS).unlock(None).await;
    assert!(
        matches!(pattern, Err(UnlockError::Pattern { .. })),
        "{pattern:?}"
    );
}

/// With a PIN given, or no credential to give, nothing is waited for before
/// the lock screen is dismissed.
#[tokio::test]
async fn a_lock_screen_that_can_be_opened_is_not_waited_for() {
    for (lock_settings, pin, ended, reads) in [
        (PIN, Some("1357"), Unlock::Entered, 1),
        (
            "echo '    CredentialType: NONE'",
            None,
            Unlock::Dismissed,
            2,
        ),
    ] {
        let device = Device {
            bouncer: true,
            ..unlocked(lock_settings, KEYGUARD_UNTIL_DISMISSED)
        };
        let (done, sent) = device.unlock(pin).await;
        assert_eq!(done.expect(lock_settings), ended, "{sent}");
        let before = sent.split("wm dismiss-keyguard").next().unwrap();
        assert_eq!(before.matches("dumpsys window").count(), reads, "{sent}");
    }
}
