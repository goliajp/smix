//! Android `DeviceControl` impl backed by `smix_adb::AdbClient`.
//!
//! Mirror of [`crate::IosDeviceControl`]. Wraps `adb` shell commands;
//! routes the cross-platform `Permission` enum to `android.permission.*`
//! grant/revoke via `pm`.

use async_trait::async_trait;
use std::path::Path;
use tokio::sync::Mutex;

use smix_adb::{AdbClient, AdbError};
use smix_driver::Platform;
use smix_simctl::DeviceControlError;

use crate::PermissionAction;
use crate::android_refusal::refused_here;

mod control;
#[path = "android_launch.rs"]
mod launch;
mod location;
mod recording;
use crate::device_control::{CrashReport, DeviceControl, Frontmost, Permission};

/// What `simctl location start` uses when `--speed` is absent, per its own
/// help text. Mirrored so a flow that omits the speed travels at the same
/// rate on both platforms.
const SIMCTL_DEFAULT_SPEED_MPS: f64 = 20.0;

/// How often the waypoint loop posts a position. A GPS receiver reports at
/// 1 Hz, and the emulator's own `mFixInterval` is 1000ms, so a faster tick
/// would only queue fixes the framework reports at this rate anyway.
const GEO_FIX_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

/// How long `wake` waits for the screen to actually come on.
///
/// Measured on API 36: the power manager reports `Awake` well inside a
/// second after `KEYCODE_WAKEUP`. Two seconds leaves room for a loaded
/// machine without letting a device that will never wake hold a run.
const WAKE_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);

use crate::great_circle::haversine_metres;

/// An `adb shell screenrecord` in flight.
///
/// `stop_recording` takes no serial and no path — the trait shape assumes the
/// implementation remembers. iOS remembers a child process; here the child is
/// on the *device*, writing to the device's filesystem, so stopping also means
/// knowing where to pull the file from and where the caller wanted it.
struct AndroidRecording {
    /// The local `adb` child. Killing it sends SIGINT down to screenrecord,
    /// which is what makes it flush a playable mp4.
    child: tokio::process::Child,
    serial: String,
    /// Where screenrecord is writing, on the device.
    remote_path: String,
    /// Where the caller asked for the file, on this machine.
    local_path: std::path::PathBuf,
}

/// Android `DeviceControl`, over `adb`.
///
/// Where a capability has no Android primitive, the method says so and
/// names the alternative rather than succeeding quietly. `smix-adb`'s
/// errors are translated by `adb_to_simctl_err`.
pub struct AndroidDeviceControl {
    client: AdbClient,
    /// The `adb shell screenrecord` in flight, if any.
    recording: Mutex<Option<AndroidRecording>>,
    /// The waypoint loop in flight, if any. iOS hands the route to
    /// CoreSimulator and forgets it; here nothing on the device walks a
    /// route, so this process does the walking.
    travel: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Per serial, what the last launch left undone, until it is read.
    launch_notes: Mutex<std::collections::HashMap<String, String>>,
}

impl Default for AndroidDeviceControl {
    fn default() -> Self {
        Self::new()
    }
}

impl AndroidDeviceControl {
    #[must_use]
    pub fn new() -> Self {
        AndroidDeviceControl {
            client: AdbClient::new(),
            recording: Mutex::new(None),
            travel: Mutex::new(None),
            launch_notes: Mutex::default(),
        }
    }

    /// The activity `am start -n` should name for this package: the
    /// package manager's answer, else the launcher in the package's own
    /// filter table. A locked user is why the first answers nothing for
    /// most apps, and is said as that rather than guessed past.
    async fn entry_point(
        &self,
        serial: &str,
        bundle_id: &str,
    ) -> Result<String, DeviceControlError> {
        let shell = |argv: &'static [&'static str]| {
            let mut argv = argv.to_vec();
            argv.push(bundle_id);
            async move { self.client.shell(serial, &argv).await.unwrap_or_default() }
        };
        let brief = shell(&[
            "cmd",
            "package",
            "resolve-activity",
            "--brief",
            "-c",
            "android.intent.category.LAUNCHER",
        ])
        .await;
        if let Some(activity) = activity_from_brief(&brief, bundle_id) {
            return Ok(activity);
        }
        let named =
            smix_adb::launcher_from_dumpsys(&shell(&["dumpsys", "package"]).await, bundle_id);
        let user = self
            .client
            .shell(serial, &["dumpsys", "user"])
            .await
            .unwrap_or_default();
        let ids = || (bundle_id.to_string(), serial.to_string());
        match (smix_adb::user_is_locked(&user), named) {
            (Some(true), _) => Err(DeviceControlError::DeviceLocked {
                bundle_id: ids().0,
                udid: ids().1,
            }),
            (_, Some(activity)) => Ok(activity),
            (_, None) => Err(DeviceControlError::NoLauncher {
                bundle_id: ids().0,
                udid: ids().1,
            }),
        }
    }

    /// Construct with an existing `AdbClient` (tests / non-PATH adb).
    #[must_use]
    pub fn with_client(client: AdbClient) -> Self {
        AndroidDeviceControl {
            client,
            recording: Mutex::new(None),
            travel: Mutex::new(None),
            launch_notes: Mutex::default(),
        }
    }
}

/// Translate an adb failure into the shared device-control error, keeping
/// the Android detail in the message.
///
/// The subcommand is prefixed with `adb` so the message names the tool that
/// actually ran. `DeviceControlError` is shared by both platforms, and a reader
/// chasing an Android failure should not be pointed at Xcode.
use crate::android_words::{activity_from_brief, shell_quoted};

pub(crate) fn adb_to_simctl_err(e: AdbError, subcommand: &str) -> DeviceControlError {
    let subcommand = &format!("adb {subcommand}");
    match e {
        AdbError::BinaryNotFound => DeviceControlError::non_zero_exit(
            subcommand,
            -1,
            "adb binary not found in PATH; install Android SDK platform-tools",
        ),
        AdbError::Spawn(io) => {
            DeviceControlError::non_zero_exit(subcommand, -1, format!("adb spawn failed: {io}"))
        }
        AdbError::NonZeroExit {
            subcommand: sub,
            code,
            stderr,
            serial,
        } => DeviceControlError::non_zero_exit(
            match serial {
                Some(s) => format!("adb -s {s} {sub}"),
                None => format!("adb {sub}"),
            },
            code,
            stderr,
        ),
        AdbError::Malformed {
            subcommand: sub,
            detail,
        } => DeviceControlError::Malformed {
            subcommand: sub,
            detail,
        },
        // The error's own text is the whole of what is known.
        e @ (AdbError::StillListed { .. }
        | AdbError::CannotStart(_)
        | AdbError::TimedOut { .. }
        | AdbError::NoSdk) => DeviceControlError::non_zero_exit(subcommand, -1, e.to_string()),
        // `AdbError` is non-exhaustive; a variant added later says its own text.
        e => DeviceControlError::non_zero_exit(subcommand, -1, e.to_string()),
    }
}

// The animation scales and their read-back judge moved beside the
// code that puts them back; the paths callers use stay.
pub use crate::android_animations::{ANDROID_ANIMATION_SCALES, animation_settings_verified};

// The parser lives in smix-adb, beside the command it reads: the runner
// bring-up in smix-capsule launches the app under test too, and it sits
// below this crate. Re-exported so the path callers already use stays.
pub use smix_adb::parse_resolved_activity;

/// Whether an adb serial names an emulator.
///
/// adb names emulators `emulator-<port>`; everything else attached is
/// something somebody is holding. Derived from the serial rather than
/// passed in, because this backend is handed a serial and nothing
/// else — and picking a column arbitrarily would report having read
/// an answer it never looked at.
#[must_use]
pub fn android_serial_is_emulator(serial: &str) -> bool {
    serial.starts_with("emulator-")
}

fn android_kind(serial: &str) -> smix_simctl::registry::DeviceKind {
    use smix_simctl::registry::DeviceKind;
    if android_serial_is_emulator(serial) {
        DeviceKind::Emulator
    } else {
        DeviceKind::PhysicalAndroid
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod launch_and_link_tests;
