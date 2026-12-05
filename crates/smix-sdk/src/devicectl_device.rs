//! `DeviceControl` for a physical iOS device, over `xcrun devicectl`.
//!
//! This implementation is mostly refusals, and that is the honest shape.
//! A simulator can be erased, have its keychain reset, have media pushed
//! into its library and its screen recorded — because it is a directory
//! on a Mac wearing a phone costume. A phone is a phone. Apple exposes
//! six of those operations to `devicectl` and no more. A per-capability
//! survey on 2026-08-06 measured the rest: of the 25 device operations
//! smix offers on a simulator, six are reachable through `devicectl`, two
//! come from the runner, two do not apply to a phone at all (`boot` and
//! `shutdown` — a phone that is on is on), and **fifteen have no
//! equivalent**. Not a harder path: no path. `erase`, `recordVideo`,
//! `location_set` and the pasteboard were among the fifteen.
//!
//! That survey was of Xcode 26. Xcode 27's `devicectl` grew `capture`,
//! `pasteboard` and `simulate location`, and the screenshot, the
//! recording pair, the two pasteboard actions and the two location
//! actions are carried out here now; the table in
//! `device_control` holds the current count, and a test holds this file
//! against it.
//!
//! So the design question is not "how do we cover the gap" but "what does
//! smix say when asked for something a phone cannot do". §9#1's third
//! constraint answers it: **loud error, never a silent no-op**. Quietly
//! doing nothing on a device is worse than refusing — the caller gets a
//! success, believes the state changed, and every assertion after that is
//! measuring a lie.
//!
//! What is *not* missing is the part that matters most: sense and act
//! both go through the XCUITest runner, not through here. Tapping,
//! typing, reading the tree and taking screenshots work on a phone
//! exactly as they do on a simulator — proven end to end on 2026-08-06.

use std::path::Path;

mod parse;
use parse::*;
mod recording;
pub use parse::{
    CAPABILITY_PASTEBOARD, ScreenshotResult, parse_screenshot_result, pasteboard_text,
};
use recording::*;
mod client;
mod control;

use async_trait::async_trait;
use smix_simctl::{DeviceControlError, SimctlClient};

use crate::device_control::{CrashReport, DeviceControl, Frontmost, Permission, PermissionAction};

/// A physical iOS device, driven through `xcrun devicectl`.
pub struct DevicectlClient {
    udid: String,
    /// `stop_recording` takes no device and no path — the trait assumes
    /// the implementation remembers. What there is to remember is the
    /// `devicectl … screen-record` child, which writes until it is told
    /// to stop. Same shape as the simulator's and Android's.
    recording: tokio::sync::Mutex<Option<DevicectlRecording>>,
    /// `None` is the general pasteboard — the one the user copies to.
    pasteboard: Option<String>,
}

/// A recording in progress: the child doing it, where it writes, and
/// where what it says goes.
struct DevicectlRecording {
    child: tokio::process::Child,
    /// Held, not read: the child prints a few lines when it stops, and
    /// a closed pipe would hand it SIGPIPE while it is saving the movie.
    _said: tokio::io::BufReader<tokio::process::ChildStdout>,
    path: std::path::PathBuf,
    /// The child's stderr, in a file rather than a pipe: a pipe nobody
    /// reads fills, and a full pipe stops the recording it belongs to.
    complaints: std::path::PathBuf,
}

/// CoreDevice's name for "this device can be screenshotted".
pub const CAPABILITY_SCREENSHOT: &str = "com.apple.coredevice.feature.capturescreenshot";
/// CoreDevice's name for "this device's screen can be recorded". Measured
/// 2026-09-19: a booted simulator lists it and records; a connected phone
/// on iOS 26.6.2 does not list it and devicectl refuses to record it. A
/// device that is shut down or disconnected lists almost nothing, so the
/// question only means something once the device is reachable.
pub const CAPABILITY_SCREEN_RECORDING: &str = "com.apple.coredevice.feature.screenrecording";

/// Does the device with this UDID list `feature` among its capabilities?
///
/// Read from `devicectl list devices --json-output`: `properties.hardware.
/// udid` to find the device — not `hardwareProperties`, which JSON version
/// 5 deprecates — and `capabilities[].featureIdentifier` for the answer.
/// A device that is not in the list is an error, not a "no": the list did
/// not say the device cannot, it said nothing about the device at all.
pub fn device_offers(json: &str, udid: &str, feature: &str) -> Result<bool, DeviceControlError> {
    let malformed = |detail: String| DeviceControlError::Malformed {
        subcommand: "devicectl list devices".into(),
        detail,
    };
    let doc: serde_json::Value =
        serde_json::from_str(json).map_err(|e| malformed(e.to_string()))?;
    let devices = doc["result"]["devices"]
        .as_array()
        .ok_or_else(|| malformed("result.devices is missing or not a list".into()))?;
    let device = devices
        .iter()
        .find(|d| d["properties"]["hardware"]["udid"].as_str() == Some(udid))
        .ok_or_else(|| {
            malformed(format!(
                "{udid} is not among the {} device(s) devicectl lists",
                devices.len()
            ))
        })?;
    let offered = device["capabilities"].as_array().is_some_and(|caps| {
        caps.iter()
            .any(|c| c["featureIdentifier"].as_str() == Some(feature))
    });
    Ok(offered)
}

/// Say no, with the three things a refusal owes the reader.
///
/// What was refused, why it cannot work here, and what to do instead. A
/// message with only the first is a dead end; smix's own guards learned
/// this twice already (`adb-guard`'s remedy line, the destructive-action
/// gate naming `allow-destructive`).
pub(crate) fn refused(action: &str) -> DeviceControlError {
    use crate::device_control::{Availability, availability};
    use smix_simctl::registry::DeviceKind;

    match availability(action, DeviceKind::PhysicalIos) {
        Some(Availability::RefusedByName { why, instead }) => DeviceControlError::non_zero_exit(
            action,
            -1,
            format!(
                "{action} is not available on a physical device: {why}\n\
                 Instead: {instead}"
            )
            .as_str(),
        ),
        // The table says this works here and this code refuses it. One of
        // them is wrong and neither can be trusted, so the message says
        // so rather than inventing a reason — the seventeen sentences
        // that used to live in these method bodies were exactly the kind
        // of second copy that drifts (`code/derive-dont-copy`).
        other => DeviceControlError::non_zero_exit(
            action,
            -1,
            format!(
                "{action} was refused on a physical device, but the platform table \
                 says {other:?}. The table and this code disagree; fix one."
            )
            .as_str(),
        ),
    }
}

/// The `devicectl` operations smix uses.
///
/// A closed set, and no count written beside it — a count is a list with
/// one entry, and this one went stale the day Xcode 27's devicectl grew
/// `capture`. Naming them as a closed set keeps the argv builder honest:
/// a new one has to be added here, and adding it means finding it in
/// `devicectl --help` first.
#[derive(Debug, Clone, Copy)]
pub enum DevicectlVerb<'a> {
    /// Start an app.
    Launch {
        /// Bundle id.
        bundle_id: &'a str,
        /// Process arguments.
        args: &'a [String],
    },
    /// Start an app on a URL. The only deeplink path a phone has.
    OpenUrl {
        /// Bundle id.
        bundle_id: &'a str,
        /// The URL to hand it.
        url: &'a str,
    },
    /// Stop a process by pid.
    Terminate {
        /// Process id on the device.
        pid: u32,
    },
    /// Install a `.app` bundle.
    Install {
        /// Path on the host.
        app_path: &'a str,
    },
    /// Remove an app.
    Uninstall {
        /// Bundle id.
        bundle_id: &'a str,
    },
    /// List what is installed.
    ListApps,
    /// Write the screen to a file. `devicectl` refuses without a
    /// destination, and says what it captured only in the JSON.
    Screenshot {
        /// Where the PNG goes, on this machine.
        destination: &'a str,
        /// Where devicectl writes what it did.
        json_output: &'a str,
    },
    /// Every device devicectl knows, with what each can do.
    ListDevices {
        /// Where devicectl writes the list.
        json_output: &'a str,
    },
    /// Record the screen to a file until interrupted.
    ScreenRecord {
        /// Where the movie goes, on this machine.
        destination: &'a str,
    },
    /// Hold the device at one coordinate until cleared.
    LocationCoordinate {
        /// Degrees north.
        latitude: f64,
        /// Degrees east.
        longitude: f64,
        /// Where devicectl writes what it set.
        json_output: &'a str,
    },
    /// Move the device along the route a file describes. Returns at once;
    /// the device keeps travelling.
    LocationRoute {
        /// The route, in devicectl's own JSON.
        route_file: &'a str,
        /// Where devicectl writes what it started.
        json_output: &'a str,
    },
    /// Stop simulating, and give the device its own location back.
    LocationClear {
        /// Where devicectl writes what it did.
        json_output: &'a str,
    },
    /// Put text on the device's pasteboard. The text arrives on stdin.
    PasteboardCopy {
        /// Where devicectl writes what it did.
        json_output: &'a str,
    },
    /// Read text off the device's pasteboard. The text is stdout, which
    /// is why the JSON can only go to a file.
    PasteboardPaste {
        /// Where devicectl writes what it read.
        json_output: &'a str,
    },
}

/// The simulated-location capability, as a device lists it.
pub const CAPABILITY_SIMULATE_LOCATION: &str = "com.apple.coredevice.feature.simulatelocation";

/// What `simctl location start` does when told no speed and no update
/// rule (`simctl help location`): 20 m/s, a fix every second. devicectl
/// has no defaults — a route without all three is a bare validation
/// error — so the same trait call is given the same meaning here.
const ROUTE_DEFAULT_SPEED_MPS: f64 = 20.0;
const ROUTE_UPDATE_INTERVAL_S: f64 = 1.0;

/// Two paths in the temp dir that nothing else is using: the pid keeps
/// processes apart and the nanoseconds keep calls apart.
fn capture_scratch(extension: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let stem = format!("smix-devicectl-{}-{nanos}", std::process::id());
    let dir = std::env::temp_dir();
    (
        dir.join(format!("{stem}.{extension}")),
        dir.join(format!("{stem}.json")),
    )
}

/// Run `xcrun devicectl` and return stdout.
///
/// One funnel, like `simctl_capture_env` — so there is one place that
/// knows how the tool is invoked, and one place to record it.
async fn run(args: &[String]) -> Result<String, DeviceControlError> {
    let mut cmd = tokio::process::Command::new("xcrun");
    cmd.arg("devicectl");
    for a in args {
        cmd.arg(a);
    }
    let out = succeeded(args, cmd.output().await?)?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `run` for the verbs whose stdin or stdout is the user's data: the
/// bytes go in and come back as they are, never through a lossy string.
async fn run_feeding(args: &[String], stdin: &[u8]) -> Result<Vec<u8>, DeviceControlError> {
    use tokio::io::AsyncWriteExt;

    let mut child = tokio::process::Command::new("xcrun")
        .arg("devicectl")
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let mut pipe = child.stdin.take().expect("stdin was piped two lines up");
    let written = pipe.write_all(stdin).await;
    // devicectl reads to end of input; the pipe has to close for it to go on.
    drop(pipe);
    // A devicectl that refuses before reading closes the pipe, and its
    // stderr says why — a broken pipe does not. Its exit is asked first.
    let out = succeeded(args, child.wait_with_output().await?)?;
    written?;
    Ok(out.stdout)
}

fn succeeded(
    args: &[String],
    out: std::process::Output,
) -> Result<std::process::Output, DeviceControlError> {
    if out.status.success() {
        return Ok(out);
    }
    Err(DeviceControlError::non_zero_exit(
        args.first().map_or("devicectl", String::as_str),
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).as_ref(),
    ))
}

/// Pull a pid out of `devicectl process launch` output.
#[cfg(test)]
mod tests;

#[cfg(test)]
mod parity_tests;

#[cfg(test)]
mod capture_tests;

#[cfg(test)]
mod pasteboard_tests;

#[cfg(test)]
mod location_tests;
