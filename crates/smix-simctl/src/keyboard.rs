//! A simulator's hardware keyboard: keys sent the way Simulator.app sends
//! the Mac's, through SimulatorKit's HID client.
//!
//! Not typed text. A typed tab is a character in the focused field; a
//! pressed Tab is what moves Full Keyboard Access from one control to the
//! next.

use std::time::Duration;

mod chord;
pub use chord::Chord;

/// Connect or disconnect the hardware keyboard of the booted simulator
/// `udid`: the device's own state in CoreSimulator, not a preference of
/// Simulator.app.
///
/// Sets and returns; whether an app on the device sees a keyboard is read
/// on the device.
#[cfg(target_os = "macos")]
pub fn set_hardware_keyboard(udid: &str, on: bool) -> Result<(), KeyboardError> {
    crate::keyboard_sys::set_hardware_keyboard(udid, on)
}

/// Connect or disconnect the hardware keyboard of the booted simulator `udid`.
#[cfg(not(target_os = "macos"))]
pub fn set_hardware_keyboard(_: &str, _: bool) -> Result<(), KeyboardError> {
    Err(KeyboardError::Toolchain(
        "a simulator's hardware keyboard needs macOS".into(),
    ))
}

/// Why a simulator's keyboard, or its lock button, was not reached or did
/// not do as asked.
#[derive(Debug, thiserror::Error)]
pub enum KeyboardError {
    /// This machine's Xcode could not be asked: a framework that did not
    /// load, or one without the symbol the keyboard is driven through.
    #[error("{0}")]
    Toolchain(String),
    /// The simulator is listed and is not booted.
    #[error("{udid} is not booted; boot it first")]
    NotBooted {
        /// The simulator asked for.
        udid: String,
    },
    /// CoreSimulator lists no such simulator.
    #[error("CoreSimulator lists no simulator {udid}")]
    NotListed {
        /// The simulator asked for.
        udid: String,
    },
    /// CoreSimulator was asked to connect or disconnect the hardware
    /// keyboard and answered NO, in the words of the error it gave, if any.
    #[error(
        "CoreSimulator did not {} the hardware keyboard of {udid}: {}",
        if *.on { "connect" } else { "disconnect" },
        .said.as_deref().filter(|s| !s.is_empty()).unwrap_or("it gave no reason")
    )]
    NotSet {
        /// The simulator asked for.
        udid: String,
        /// Whether it was asked to connect.
        on: bool,
        /// The error's localized description; `None` when it gave none.
        said: Option<String>,
    },
    /// SimulatorKit's HID client was not made for the simulator. The words
    /// of the error it gave are kept, and are not in the sentence.
    #[error("SimulatorKit gave no keyboard for {udid}")]
    NoClient {
        /// The simulator asked for.
        udid: String,
        /// The error's localized description; `None` when it gave none.
        said: Option<String>,
    },
    /// SimulatorKit's message function, called in this process, gave no
    /// message for a key.
    #[error("SimulatorKit made no message for key {usage:#x}")]
    NoKeyMessage {
        /// The key's HID usage.
        usage: u32,
    },
    /// SimulatorKit's message function, called in this process, gave no
    /// message for the lock button.
    #[error("SimulatorKit made no message for the lock button")]
    NoLockMessage,
}

/// How long a key stays down, and how long between chords: a focus move is
/// animated, and a key sent during it lands on the control being left.
#[cfg(target_os = "macos")]
const DOWN: Duration = Duration::from_millis(50);
#[cfg(target_os = "macos")]
const BETWEEN: Duration = Duration::from_millis(500);

/// Press `chords` one after another on the booted simulator `udid`.
///
/// Sends and returns; what the app did with them is the caller's to look at.
#[cfg(target_os = "macos")]
pub async fn press(udid: &str, chords: &[Chord]) -> Result<(), KeyboardError> {
    // one client for the whole sequence; messages are sent asynchronously,
    // so the last key is given its gap before the client goes
    let keyboard = crate::keyboard_sys::Keyboard::open(udid)?;
    for chord in chords {
        press_chord(&keyboard, chord, DOWN).await?;
        tokio::time::sleep(BETWEEN).await;
    }
    Ok(())
}

/// What sends one key going down or coming up, by USB HID usage.
#[cfg(any(target_os = "macos", test))]
pub(crate) trait KeySender {
    fn send(&self, usage: u32, down: bool) -> Result<(), KeyboardError>;
}

/// One chord on `keys`: its keys down in order, held, and up in reverse.
///
/// A send that fails leaves no key held: every key that went down is let
/// go, and the first error is the one returned.
#[cfg(any(target_os = "macos", test))]
async fn press_chord(
    keys: &impl KeySender,
    chord: &Chord,
    held: Duration,
) -> Result<(), KeyboardError> {
    let mut down = Vec::with_capacity(chord.usages.len());
    let mut failed = None;
    for u in &chord.usages {
        match keys.send(*u, true) {
            Ok(()) => down.push(*u),
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    if failed.is_none() {
        tokio::time::sleep(held).await;
    }
    for u in down.iter().rev() {
        if let Err(e) = keys.send(*u, false) {
            failed.get_or_insert(e);
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Press `chords` one after another on the booted simulator `udid`.
#[cfg(not(target_os = "macos"))]
pub async fn press(_: &str, _: &[Chord]) -> Result<(), KeyboardError> {
    Err(KeyboardError::Toolchain(
        "a simulator's keyboard needs macOS".into(),
    ))
}

/// Press and let go of the lock button.
#[cfg(target_os = "macos")]
async fn press_lock(udid: &str) -> Result<(), KeyboardError> {
    let keyboard = crate::keyboard_sys::Keyboard::open(udid)?;
    keyboard.lock_button(true)?;
    tokio::time::sleep(DOWN).await;
    keyboard.lock_button(false)?;
    tokio::time::sleep(BETWEEN).await;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
async fn press_lock(_: &str) -> Result<(), KeyboardError> {
    Err(KeyboardError::Toolchain(
        "a simulator's lock button needs macOS".into(),
    ))
}

/// `notifyutil -g`'s answer: `<name> <state>`.
fn notify_state(said: &str) -> Option<u64> {
    said.split_whitespace().last()?.parse().ok()
}

/// What locking a simulator came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Locked {
    /// It read as locked before anything was pressed.
    Already,
    /// The button was pressed and it then read as locked.
    Read,
    /// The button was pressed and the state was read as unlocked.
    ReadUnlocked(String),
    /// The button was pressed and the lock was not read: why.
    NotRead(String),
}

/// One look at the lock state after the button: the answer when there is
/// one, `None` to look again. `last` says the time to look has run out.
fn after_the_button(udid: &str, read: Result<bool, String>, last: bool) -> Option<Locked> {
    match read {
        Ok(true) => Some(Locked::Read),
        Ok(false) if last => Some(Locked::ReadUnlocked(format!(
            "{udid} reads as not locked 5 s after its lock button"
        ))),
        Ok(false) => None,
        Err(e) => Some(Locked::NotRead(format!(
            "the lock button was pressed and the lock state could not be read: {e}"
        ))),
    }
}

const LOCK_STATE: &str = "com.apple.springboard.lockstate";
const ACCESSIBILITY: &str = "com.apple.Accessibility";
const FULL_ACCESS: &str = "FullKeyboardAccessEnabled";

impl crate::SimctlClient {
    /// Whether the simulator's screen is locked.
    pub async fn is_locked(&self, udid: &str) -> Result<bool, crate::DeviceControlError> {
        let said = crate::simctl_run(&["spawn", udid, "notifyutil", "-g", LOCK_STATE]).await?;
        match notify_state(&said) {
            Some(n) => Ok(n != 0),
            None => Err(crate::DeviceControlError::non_zero_exit(
                "notifyutil",
                1,
                format!("{LOCK_STATE} read as {said:?}"),
            )),
        }
    }

    /// Lock the simulator's screen. One already locked is left alone: the
    /// button pressed on it would only light it up.
    ///
    /// # Errors
    ///
    /// The lock state could not be read before the button, or the button
    /// could not be pressed. Once it has been, what follows is a
    /// [`Locked`], not an error.
    pub async fn lock(&self, udid: &str) -> Result<Locked, crate::DeviceControlError> {
        let failed = |source| crate::DeviceControlError::LockButton { source };
        if self.is_locked(udid).await? {
            return Ok(Locked::Already);
        }
        press_lock(udid).await.map_err(failed)?;
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            // a look that began before the deadline still counts
            let looked = std::time::Instant::now();
            let read = self.is_locked(udid).await.map_err(|e| e.to_string());
            if let Some(locked) = after_the_button(udid, read, looked >= deadline) {
                return Ok(locked);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Whether Full Keyboard Access is written as on. A simulator where
    /// nobody set it has it off.
    pub async fn full_keyboard_access(
        &self,
        udid: &str,
    ) -> Result<bool, crate::DeviceControlError> {
        match self
            .spawn_defaults(udid, &["read", ACCESSIBILITY, FULL_ACCESS])
            .await
        {
            Ok(s) => Ok(s.trim() == "1"),
            Err(crate::DeviceControlError::NonZeroExit { ref stderr, .. })
                if crate::defaults_key_is_absent(stderr) =>
            {
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    /// Write Full Keyboard Access. On takes effect at the next boot
    /// (measured, iPadOS 27); off at once.
    pub async fn set_full_keyboard_access(
        &self,
        udid: &str,
        on: bool,
    ) -> Result<(), crate::DeviceControlError> {
        let value = if on { "true" } else { "false" };
        self.spawn_defaults(udid, &["write", ACCESSIBILITY, FULL_ACCESS, "-bool", value])
            .await
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Key sends written down; the send numbered `fails` is refused.
    struct Sent {
        log: std::sync::Mutex<Vec<(u32, bool)>>,
        fails: Option<usize>,
    }

    impl KeySender for Sent {
        fn send(&self, usage: u32, down: bool) -> Result<(), KeyboardError> {
            let mut log = self.log.lock().expect("log");
            let nth = log.len();
            log.push((usage, down));
            if self.fails == Some(nth) {
                return Err(KeyboardError::NoKeyMessage {
                    usage: u32::try_from(nth).expect("few sends"),
                });
            }
            Ok(())
        }
    }

    async fn sends(spelled: &str, fails: Option<usize>) -> (Result<(), String>, Vec<(u32, bool)>) {
        let keys = Sent {
            log: std::sync::Mutex::default(),
            fails,
        };
        let chord: Chord = spelled.parse().expect("a chord");
        let done = press_chord(&keys, &chord, Duration::ZERO)
            .await
            .map_err(|e| e.to_string());
        (done, keys.log.into_inner().expect("log"))
    }

    const CMD: u32 = 0xE3;
    const SHIFT: u32 = 0xE1;
    const A: u32 = 0x04;

    #[tokio::test]
    async fn a_chord_goes_down_in_order_and_up_in_reverse() {
        let (done, log) = sends("cmd+shift+a", None).await;
        assert_eq!(done, Ok(()));
        assert_eq!(
            log,
            [
                (CMD, true),
                (SHIFT, true),
                (A, true),
                (A, false),
                (SHIFT, false),
                (CMD, false)
            ]
        );
    }

    #[tokio::test]
    async fn a_key_that_does_not_go_down_leaves_no_modifier_held() {
        // the main key's send fails: it never went down, both modifiers come up
        let (done, log) = sends("cmd+shift+a", Some(2)).await;
        assert_eq!(
            done,
            Err("SimulatorKit made no message for key 0x2".to_string())
        );
        assert_eq!(
            log,
            [
                (CMD, true),
                (SHIFT, true),
                (A, true),
                (SHIFT, false),
                (CMD, false)
            ]
        );
    }

    #[tokio::test]
    async fn a_key_that_does_not_come_up_does_not_keep_the_others_down() {
        let (done, log) = sends("cmd+shift+a", Some(3)).await;
        assert_eq!(
            done,
            Err("SimulatorKit made no message for key 0x3".to_string())
        );
        assert_eq!(
            log[3..],
            [(A, false), (SHIFT, false), (CMD, false)],
            "every key that went down is let go"
        );
    }

    #[test]
    fn a_notify_state_is_the_number_at_the_end() {
        assert_eq!(notify_state("com.apple.springboard.lockstate 1\n"), Some(1));
        assert_eq!(notify_state("com.apple.springboard.lockstate 0"), Some(0));
        assert_eq!(notify_state("Failed"), None);
        assert_eq!(notify_state(""), None);
    }

    #[test]
    fn a_pressed_button_is_locked_only_once_the_state_reads_so() {
        let look = |read: Result<bool, &str>, last| {
            after_the_button("U", read.map_err(str::to_owned), last)
        };
        assert_eq!(look(Ok(true), false), Some(Locked::Read));
        assert_eq!(look(Ok(true), true), Some(Locked::Read));
        assert_eq!(look(Ok(false), false), None);
        assert_eq!(
            look(Ok(false), true),
            Some(Locked::ReadUnlocked(
                "U reads as not locked 5 s after its lock button".into()
            ))
        );
        assert_eq!(
            look(Err("notifyutil exited 1"), false),
            Some(Locked::NotRead(
                "the lock button was pressed and the lock state could not be read: notifyutil exited 1"
                    .into()
            ))
        );
    }

    #[test]
    fn a_simulator_s_lock_reads_the_same_at_its_last_two_looks() {
        let unlocked = |last| after_the_button("U", Ok(false), last);
        assert_eq!(unlocked(false), None, "there is time for another look");
        assert!(matches!(unlocked(true), Some(Locked::ReadUnlocked(_))));
    }
}
