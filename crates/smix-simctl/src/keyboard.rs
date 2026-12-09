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
pub fn set_hardware_keyboard(udid: &str, on: bool) -> Result<(), String> {
    crate::keyboard_sys::set_hardware_keyboard(udid, on)
}

/// Connect or disconnect the hardware keyboard of the booted simulator `udid`.
#[cfg(not(target_os = "macos"))]
pub fn set_hardware_keyboard(_: &str, _: bool) -> Result<(), String> {
    Err("a simulator's hardware keyboard needs macOS".into())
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
pub async fn press(udid: &str, chords: &[Chord]) -> Result<(), String> {
    // one client for the whole sequence; messages are sent asynchronously,
    // so the last key is given its gap before the client goes
    let keyboard = crate::keyboard_sys::Keyboard::open(udid)?;
    for chord in chords {
        for u in &chord.usages {
            keyboard.send(*u, true)?;
        }
        tokio::time::sleep(DOWN).await;
        for u in chord.usages.iter().rev() {
            keyboard.send(*u, false)?;
        }
        tokio::time::sleep(BETWEEN).await;
    }
    Ok(())
}

/// Press `chords` one after another on the booted simulator `udid`.
#[cfg(not(target_os = "macos"))]
pub async fn press(_: &str, _: &[Chord]) -> Result<(), String> {
    Err("a simulator's keyboard needs macOS".into())
}

/// Press and let go of the lock button.
#[cfg(target_os = "macos")]
async fn press_lock(udid: &str) -> Result<(), String> {
    let keyboard = crate::keyboard_sys::Keyboard::open(udid)?;
    keyboard.lock_button(true)?;
    tokio::time::sleep(DOWN).await;
    keyboard.lock_button(false)?;
    tokio::time::sleep(BETWEEN).await;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
async fn press_lock(_: &str) -> Result<(), String> {
    Err("a simulator's lock button needs macOS".into())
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
    /// The button was pressed and the lock was not read: why.
    NotRead(String),
}

/// One look at the lock state after the button: the answer when there is
/// one, `None` to look again. `last` says the time to look has run out.
fn after_the_button(udid: &str, read: Result<bool, String>, last: bool) -> Option<Locked> {
    match read {
        Ok(true) => Some(Locked::Read),
        Ok(false) if last => Some(Locked::NotRead(format!(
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
        let failed = |e: String| crate::DeviceControlError::non_zero_exit("lock", 1, e);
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
            Some(Locked::NotRead(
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
}
