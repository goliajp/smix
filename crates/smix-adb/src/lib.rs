//! smix-adb — Android Debug Bridge (adb) child_process wrapper.
//!
//! Counterpart of `smix_simctl::SimctlClient` for Android. Used by
//! `smix_sdk::AndroidDeviceControl` to implement the `DeviceControl`
//! trait on Android.
//!
//! Real-device invocations need a booted emulator, so tests requiring a
//! live `adb` are gated behind the `ignore` attribute.
//!
//! ## Wire model
//!
//! Each `AdbClient` method spawns `adb -s <serial> <subcommand> ...` via
//! tokio process, captures stdout+stderr, surfaces non-zero exit / spawn
//! failure as [`AdbError`] variants. No retries — caller-side concern.

#![doc(html_root_url = "https://docs.smix.dev/smix-adb")]

use serde::{Deserialize, Serialize};
use std::io;
pub mod accessibility;
mod animation_scales;
pub mod avd;
mod avd_name;
mod binary;
mod boot_wait;
pub mod bounded;
pub mod broadcast;
mod crash;
pub mod device_state;
mod emulator_process;
mod emulator_start;
pub mod environment;
pub mod exit_info;
pub mod forwarding;
pub mod front;
mod launch;
mod launcher;
mod launcher_lookup;
pub mod listing;
mod live;
pub mod logcat;
mod no_answer;
mod not_up_yet;
mod one_shot;
mod package_answer;
pub mod packages;
mod parse;
pub mod recording;
mod runtime_permission;
pub mod screen_state;
pub mod server;
pub mod settings;
pub mod shutdown;
mod split_screen;
mod starts_cache;
pub mod system_ui;
mod unlock;
pub mod wait;
pub use parse::*;
mod resumed;
pub use resumed::*;
mod client {
    mod device;
    mod emulator;
    mod run;
}

pub use avd_name::{AVD_NAME_BOUND, NameUnread};
pub use binary::{
    AdbSource, adb_path, adb_usable, device_command, did_not_start, resolve_adb, sdk_candidates,
    sdk_root, std_command,
};
pub use boot_wait::{BootReading, Held, Service, same_boot};
pub use crash::{
    CrashLoop, CrashReport, ENDED_AT_SHUTDOWN, crash_loops, crash_loops_at, crash_time,
};
pub use emulator_process::{
    EmulatorProcess, emulator_process, emulator_processes, emulator_processes_read, emulators_of,
    process_of_avd, process_on,
};
pub use emulator_start::EmulatorStartError;
pub use launch::{LAUNCH_DRAWS_WITHIN, Launched, start_launcher_activity};
pub use launcher::{
    UserState, launcher_from_dumpsys, parse_resolved_activity, started_users_line, user_is_locked,
    user_state,
};
pub use launcher_lookup::{Launcher, Reading, lookup_launcher};
pub use live::{AvdUnknown, ListedDevice, ready_serials};
pub use no_answer::NoAnswer;
pub use one_shot::{ForwardError, InstallError, LaunchError};
pub use split_screen::{
    Bounds, StackTask, Stacks, divider_takes_touch, parse_density, parse_stack_list, split_pair,
};
pub use unlock::{Unlock, UnlockError, credential_is_set, credential_type, typeable_credential};

use std::path::Path;
use thiserror::Error;
use tokio::process::Command;

/// Failure variants for any `adb` invocation.
///
/// `#[non_exhaustive]`: a way adb can fail that smix learns to name is a
/// new variant, and that should not cost callers a major version.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum AdbError {
    /// Failed to spawn `adb` (missing binary / PATH lookup / fork failure).
    #[error("spawn adb failed: {0}")]
    Spawn(#[source] io::Error),
    /// The device may not be sent anything now, so adb was not run.
    #[error("{0}")]
    Refused(smix_lease::reach::Refused),
    /// `adb` was not found in PATH at all.
    #[error("adb binary not found in PATH; install Android SDK platform-tools")]
    BinaryNotFound,
    /// No Android SDK in any place smix looks.
    #[error(
        "no Android SDK found: set ANDROID_HOME, or install it at its default location (~/Library/Android/sdk on a Mac)"
    )]
    NoSdk,
    /// The adb in use does not start; the reason is in the text.
    #[error("{0}")]
    CannotStart(String),
    /// `adb <sub>` did not answer within its limit.
    #[error("adb {subcommand} did not answer in {} s{}", after.as_secs(), serial.as_deref().map(|s| format!(" on {s}")).unwrap_or_default())]
    TimedOut {
        /// The command as run, e.g. `"emu kill"`.
        subcommand: String,
        /// Device serial if scoped to one.
        serial: Option<String>,
        /// The limit that passed.
        after: std::time::Duration,
    },
    /// `adb <sub>` exited non-zero.
    ///
    /// The message carries the whole command. Naming only the subcommand
    /// makes every failure under `adb shell` — `pm clear`, `pm revoke`,
    /// `screenrecord` — report itself as "shell", which tells a reader
    /// nothing about what broke.
    #[error("adb {subcommand} exited {code}: {stderr}")]
    NonZeroExit {
        /// The command as run, e.g. `"shell pm clear com.example"`.
        subcommand: String,
        /// Device serial if scoped to one (None for global like `devices`).
        serial: Option<String>,
        /// Exit code from `adb`.
        code: i32,
        /// Captured stderr, with stdout also reported for uninstall failures.
        stderr: String,
    },
    /// A shell command exited because a system service every booted device
    /// has was not there: the device has not finished starting. The command
    /// did nothing; of several joined into one, those before the one that
    /// failed were carried out.
    ///
    /// Since smix 27.0.0.
    #[error(
        "{serial} has not finished starting, so `{}` {}: it exited {code} \
         with {stderr:?}. This answer comes from a device still booting or from one whose \
         system is restarting; which of the two was not read. Run the command again once it \
         has booted; `smix sim boot --device {serial}` waits for an emulator adb lists",
        subcommand.strip_prefix("shell ").unwrap_or(subcommand),
        not_up_yet::undone(subcommand)
    )]
    Starting {
        /// The command as run, e.g. `"shell input keyevent KEYCODE_SLEEP"`.
        subcommand: String,
        /// The device.
        serial: String,
        /// Exit code from `adb`.
        code: i32,
        /// What it said: which service was not found.
        stderr: String,
    },
    /// `adb <sub>` exited 0 but stdout didn't match the expected shape.
    #[error("adb {subcommand} returned malformed output: {detail}")]
    Malformed {
        /// Subcommand name.
        subcommand: String,
        /// Parser-side detail.
        detail: String,
    },
    /// This machine's process table could not say which emulators run; the
    /// reason is in the text.
    #[error("which emulators run here was not read: {0}")]
    ProcessesUnread(String),
    /// `emu kill` was accepted and adb still listed the emulator when the
    /// wait ran out. Nothing further was sent to it: an emulator killed
    /// while it quits is the one that leaves a crash dialog behind.
    #[error(
        "{serial} was still listed by adb {}s after `emu kill`; it has not quit, and nothing further was sent to it",
        waited.as_secs()
    )]
    StillListed {
        /// The emulator's serial.
        serial: String,
        /// How long adb was asked before giving up.
        waited: std::time::Duration,
    },
}

impl From<io::Error> for AdbError {
    fn from(e: io::Error) -> Self {
        match smix_lease::reach::Refused::of(&e) {
            Some(refused) => AdbError::Refused(refused.clone()),
            None => AdbError::Spawn(e),
        }
    }
}

impl AdbError {
    /// Whether this machine has no adb at all. Any other error is of an
    /// adb that is here, so what it would have said is unknown.
    #[must_use]
    pub fn is_absent(&self) -> bool {
        match self {
            AdbError::Spawn(e) => e.kind() == io::ErrorKind::NotFound,
            AdbError::BinaryNotFound | AdbError::NoSdk => true,
            AdbError::CannotStart(_)
            | AdbError::Refused(_)
            | AdbError::TimedOut { .. }
            | AdbError::NonZeroExit { .. }
            | AdbError::Starting { .. }
            | AdbError::Malformed { .. }
            | AdbError::ProcessesUnread(_)
            | AdbError::StillListed { .. } => false,
        }
    }
}

/// One Android device known to `adb devices -l`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdbDevice {
    /// Serial (e.g. `"emulator-5554"` or `"0a1b2c3d"`).
    pub serial: String,
    /// State: `"device"` (ready), `"offline"`, `"unauthorized"`, etc.
    pub state: String,
    /// `product:` field (often the same as model on emulators).
    pub product: Option<String>,
    /// `model:` field (e.g. `"sdk_gphone64_arm64"`, `"Pixel_2"`).
    pub model: Option<String>,
    /// `device:` field (codename, e.g. `"emu64a"`, `"walleye"`).
    pub device: Option<String>,
    /// `transport_id:` field (numeric transport ID).
    pub transport_id: Option<String>,
}

/// Client wrapping `adb` invocations.
///
/// Construction is cheap — the adb it runs is [`adb_path`]'s unless one
/// is named. No persistent state.
#[derive(Debug, Default, Clone)]
pub struct AdbClient {
    /// Override the `adb` binary path; defaults to [`adb_path`].
    binary: Option<String>,
}

/// How long one adb command may take before smix stops waiting. A limit
/// past anything a working command takes: it exists so that an adb that
/// never returns ends a run with its name, not so that slow ones fail.
fn command_limit(subcommand: &str) -> std::time::Duration {
    let secs = match subcommand.split_whitespace().next() {
        Some("install") => 600,
        // asked while reporting a console that went silent; the report
        // waits no longer on it than on the read it reports
        Some("get-state") => AVD_NAME_BOUND.as_secs(),
        // `kill` is the console command that takes longest
        Some("emu") => bounded::KILL_BOUND.as_secs(),
        // the server on this machine answers these, not a device
        Some("devices" | "forward") => bounded::SERVER_BOUND.as_secs(),
        _ => 300,
    };
    std::time::Duration::from_secs(secs)
}

// -------------------- unit tests -------------------------------------------

/// Where an emulator starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootFrom {
    /// Resume the AVD's Quick Boot snapshot, the emulator's default.
    Snapshot,
    /// Boot the system from scratch and ignore the snapshot. A snapshot
    /// saves whatever state the device was in when it stopped, a dead
    /// system UI included, and restores it on every later boot.
    Cold,
}

/// The emulator's command line, after the binary.
pub fn emulator_args(avd: &str, port: Option<u16>, boot: BootFrom) -> Vec<String> {
    let mut args = vec![
        "-avd".to_string(),
        avd.to_string(),
        "-no-boot-anim".to_string(),
    ];
    if let Some(port) = port {
        args.extend(["-port".to_string(), port.to_string()]);
    }
    if boot == BootFrom::Cold {
        args.push("-no-snapshot-load".to_string());
    }
    args
}

fn console_port(serial: &str) -> Result<u16, EmulatorStartError> {
    serial
        .rsplit('-')
        .next()
        .and_then(|p| p.parse::<u16>().ok())
        .ok_or_else(|| EmulatorStartError::NotAConsoleSerial {
            serial: serial.to_string(),
        })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod console_port_tests;
