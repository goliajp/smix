//! What connects or disconnects a simulator's hardware keyboard.
//!
//! CoreSimulator is the only one a release build has. A debug build takes
//! a stand-in when a test names a file in [`STAND_IN`]: the write is
//! appended there as `<udid> on|off`, so a test on a machine without
//! CoreSimulator still reaches the read that follows the write.

use smix_simctl::keyboard::KeyboardError;

/// The keyboard's switch on the host.
pub(super) trait KeyboardSwitch {
    /// Connect (`on`) or disconnect the keyboard of the booted simulator `udid`.
    fn set(&self, udid: &str, on: bool) -> Result<(), KeyboardError>;
}

/// CoreSimulator's own state of the device.
struct CoreSimulator;

impl KeyboardSwitch for CoreSimulator {
    fn set(&self, udid: &str, on: bool) -> Result<(), KeyboardError> {
        smix_simctl::keyboard::set_hardware_keyboard(udid, on)
    }
}

/// The variable a test names its stand-in's file in.
#[cfg(debug_assertions)]
pub(super) const STAND_IN: &str = "SMIX_HARDWARE_KEYBOARD_STAND_IN";

/// Each write appended to a file of the test's own.
#[cfg(debug_assertions)]
struct StandIn(std::path::PathBuf);

#[cfg(debug_assertions)]
impl KeyboardSwitch for StandIn {
    fn set(&self, udid: &str, on: bool) -> Result<(), KeyboardError> {
        use std::io::Write;
        let word = if on { "on" } else { "off" };
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.0)
            .expect("the stand-in's file is the test's own and writable");
        writeln!(file, "{udid} {word}").expect("the stand-in's file is writable");
        Ok(())
    }
}

/// The switch this process uses.
pub(super) fn switch() -> Box<dyn KeyboardSwitch> {
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os(STAND_IN) {
        return Box::new(StandIn(file.into()));
    }
    Box::new(CoreSimulator)
}
