//! Why an emulator was not started: the three ways starting one fails,
//! kept apart so a caller can say whose failure each is.

use std::io;
use thiserror::Error;

/// The emulator program was not started. Its sentences are the ones the
/// same failures said as an [`crate::AdbError`].
#[derive(Debug, Error)]
pub enum EmulatorStartError {
    /// The serial asked for does not end in a console port.
    #[error(
        "adb start_emulator_on returned malformed output: {serial} does not end in a console \
         port, so there is no way to start the emulator that would answer to it"
    )]
    NotAConsoleSerial {
        /// The serial asked for.
        serial: String,
    },
    /// No Android SDK in any place smix looks.
    #[error(
        "no Android SDK found: set ANDROID_HOME, or install it at its default location (~/Library/Android/sdk on a Mac)"
    )]
    NoSdk,
    /// The console log could not be made, or the program not spawned.
    #[error("spawn adb failed: {0}")]
    Spawn(#[from] io::Error),
}
