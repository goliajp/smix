//! `DeviceControl` trait: cross-platform sim/host control.
//!
//! Two-trait architecture: pairs with [`smix_driver::Driver`]
//! (sense+act).
//!
//! Methods on this trait wrap host-side simulator/emulator control
//! commands (`xcrun simctl` for iOS, `adb` for Android).
//! Sense+act methods (tap/find/etc) live on [`smix_driver::Driver`].

use async_trait::async_trait;
use smix_simctl::registry::DeviceKind;
use smix_simctl::{DeviceControlError, SimctlClient};
use std::path::Path;

pub use crate::PermissionAction;

/// The app a device has in front, as the device names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontmost {
    /// The package or bundle that owns what is on screen.
    pub package: String,
    /// The entry point inside it, spelled the way the platform spells
    /// it — on Android that is the resumed activity, leading dot and
    /// all, so it compares against what a manifest says.
    pub activity: String,
}

/// One crash a device recorded. Re-exported from the adb layer so a
/// caller holds one type whatever kind of device answered.
pub use smix_adb::CrashReport;

pub use crate::permission_name::Permission;

mod levels;
mod table;
mod verbs;
pub use {levels::*, table::*, verbs::*};

/// Sim/host control trait. The iOS impl wraps `xcrun simctl`; the
/// Android impl wraps `adb`.
///
/// Methods take `udid: &str` first (iOS terminology; Android maps this
/// to the device serial). All return `Result<_, DeviceControlError>` — the
/// Android impl wraps adb errors into the same enum.
///
/// # Levels
///
/// Whether one action can be carried out on one kind of device.
///
/// Two answers, never three. A cell either works or refuses by name, and
/// "refuses by name" means it can say what it refused, why, and what to
/// do instead — a message with only the first is a dead end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// There is an implementation for this kind of device.
    Works,
    /// There is not, and here is what to say about it.
    RefusedByName {
        /// Why this device cannot do it.
        why: &'static str,
        /// What to do instead. Never empty: `adb-guard` and the
        /// destructive gate both learned that a refusal without a way
        /// out gets worked around rather than read.
        instead: &'static str,
    },
}

/// What one action does on one kind of device, or `None` if the table
/// has never heard of the action.
#[must_use]
pub fn availability(action: &str, kind: DeviceKind) -> Option<Availability> {
    let idx = DeviceKind::ALL.iter().position(|k| *k == kind)?;
    ACTION_PLATFORMS
        .iter()
        .find(|(name, _)| *name == action)
        .map(|(_, row)| row[idx])
}

/// Every method here is classified in [`ACTION_LEVELS`], and the two
/// heavier classes have a gated counterpart on
/// [`crate::leased::Leased`], which can only be obtained by taking the
/// device's lease:
///
/// - `Device` and `Destructive` methods change the device outside the app
///   under test, or take data away. Call them through `Leased` so a
///   second process cannot do it to a device you are using, and so an
///   abandoned session is settled before yours begins.
/// - `Observe` and `App` methods need no lease.
///
/// The heavier methods remain callable here because they are published
/// API and removing them is a major-version change. New call sites should
/// go through `Leased`.
#[async_trait]
pub trait DeviceControl: Send + Sync {
    /// Platform identifier. Returns `smix_driver::Platform`.
    fn platform(&self) -> smix_driver::Platform;

    /// iOS-only escape hatch: downcast to `&SimctlClient` for legacy
    /// `App::simctl()` API surface. Android impl returns `None`.
    fn as_ios_simctl(&self) -> Option<&SimctlClient> {
        None
    }

    // === Lifecycle ===

    /// What the last launch on `udid` left undone, handed over once: on
    /// Android, an app that had not drawn when the launch stopped waiting.
    /// `None` when it finished, and where the platform cannot tell.
    async fn take_launch_note(&self, _udid: &str) -> Option<String> {
        None
    }

    async fn launch(&self, udid: &str, bundle_id: &str) -> Result<u32, DeviceControlError>;
    /// Launch with process arguments, and on Android with an explicit
    /// entry point.
    ///
    /// `activity` is `None` unless a flow's app config named one. The
    /// Android side resolved every launch to `<pkg>/.MainActivity`
    /// before this parameter existed, which is right for a scaffolded
    /// app and wrong for every AOSP one; `None` now means "ask the
    /// package manager" rather than "assume". iOS ignores it — a
    /// bundle id already names what to launch.
    async fn launch_with_args(
        &self,
        udid: &str,
        bundle_id: &str,
        args: &[String],
        activity: Option<&str>,
    ) -> Result<u32, DeviceControlError>;
    async fn terminate(&self, udid: &str, bundle_id: &str) -> Result<(), DeviceControlError>;
    async fn install(&self, udid: &str, app_path: &str) -> Result<(), DeviceControlError>;
    async fn uninstall(&self, udid: &str, bundle_id: &str) -> Result<(), DeviceControlError>;
    async fn keychain_reset(&self, udid: &str) -> Result<(), DeviceControlError>;

    /// Push the device's animations as low as this platform allows,
    /// then read the settings back and refuse if they did not take.
    ///
    /// `quiet = true` is what a run asks for at its start; `false` is
    /// what it asks for at its end, and puts back what the device had
    /// before the first `true` — recorded on the machine, so a run
    /// that died by SIGKILL is made good by the next one. `--animations`
    /// asks for neither.
    ///
    /// How low differs by platform and the difference is not papered
    /// over. Android zeroes three scales, which really is off. **iOS
    /// does nothing**, because nothing on the host can: `simctl ui` has
    /// no motion option, `simctl spawn … defaults write` cannot write
    /// any domain, and XCUITest runs in its own process so
    /// `UIView.setAnimationsEnabled(false)` cannot reach the app. This
    /// interface first claimed iOS got Reduce Motion; a device said
    /// otherwise.
    ///
    /// Reading back is not belt-and-braces. `simctl ui appearance` is
    /// documented per-simulator and behaves globally; a setting written
    /// by smix is not believed until the device repeats it. A switch
    /// that reports success while the device kept animating is worse
    /// than no switch — the run that follows looks deterministic and is
    /// not.
    ///
    /// The default refuses. It used to answer `Ok(())`, three lines under
    /// the sentence above saying that a switch reporting success while
    /// the device keeps animating is worse than no switch — the comment
    /// was right and the code was the thing it warned about. Every
    /// backend in the tree overrides this, so the default was only ever
    /// waiting for the next one, which would have inherited a silent
    /// no-op for free (§9 #1: loud error, never quiet degradation).
    async fn set_animations_quiet(
        &self,
        _id: &str,
        _quiet: bool,
    ) -> Result<(), DeviceControlError> {
        Err(DeviceControlError::non_zero_exit(
            "set_animations_quiet",
            -1,
            "this device backend has not said whether it can quiet animations. \
             Answering yes without doing anything would make the run that \
             follows look deterministic when it is not.",
        ))
    }

    /// Revoke every privacy permission the app has been granted.
    ///
    /// Companion to [`Self::clear_app_sandbox`]; together they are the
    /// in-place replacement for `launchApp: clearState: true`, which avoids
    /// uninstall-and-reinstall and the XCUITest binding loss that follows.
    ///
    /// Required, deliberately. This defaulted to `Ok(())` "so non-iOS
    /// device controls keep compiling", and the result was that
    /// `clearState: true` on Android reported success while clearing
    /// nothing — the planner emits this op whatever the platform. A device
    /// control that cannot do this has to say so out loud.
    async fn privacy_reset_all(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError>;

    /// Wipe the app's persisted data without uninstalling it, so the
    /// test binding survives.
    ///
    /// Required for the same reason as [`Self::privacy_reset_all`].
    async fn clear_app_sandbox(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError>;

    /// Delete a single key from the target app's persisted
    /// user-defaults / preferences store. iOS: `simctl spawn defaults
    /// delete <bundle> <key>` (NSUserDefaults via the sim's cfprefsd).
    /// Returns `Ok(true)` when the key existed, `Ok(false)` when
    /// already absent (both are the "ensure absent" target state).
    ///
    /// Default impl errors explicitly — Android SharedPreferences has
    /// no host-side per-key deletion path (files are app-private;
    /// `pm clear` is the whole-store hammer, which is `clearAppData`'s
    /// job, not this verb's). NOT a silent no-op: a consumer relying
    /// on the deletion for test correctness must hear that it didn't
    /// happen.
    async fn user_defaults_delete(
        &self,
        _udid: &str,
        _bundle_id: &str,
        _key: &str,
    ) -> Result<bool, DeviceControlError> {
        Err(DeviceControlError::non_zero_exit(
            "user-defaults-delete",
            1,
            "clearUserDefaults is not supported on this platform (iOS simulator only — \
             Android SharedPreferences has no host-side per-key deletion; use clearAppData \
             for a full store wipe)",
        ))
    }

    // === Lifecycle ancillary ===

    async fn open_url(&self, udid: &str, url: &str) -> Result<(), DeviceControlError>;
    async fn send_push(
        &self,
        udid: &str,
        bundle_id: &str,
        apns_json_path: &str,
    ) -> Result<(), DeviceControlError>;
    async fn screenshot(&self, udid: &str) -> Result<Vec<u8>, DeviceControlError>;

    /// Capture a frame preferring the fast raw-BGRA path (iOS: resident
    /// IOSurface host, ~0.3 ms, skips the PNG encode+decode round-trip for
    /// diff-loop consumers). The default impl wraps [`screenshot`](Self::screenshot)
    /// as a PNG frame, so backends without a direct path (Android) keep
    /// working unchanged.
    ///
    /// Since smix 2.0.0.
    async fn capture_bgra(
        &self,
        udid: &str,
    ) -> Result<smix_simctl::surface_capture::CapturedFrame, DeviceControlError> {
        self.screenshot(udid)
            .await
            .map(smix_simctl::surface_capture::CapturedFrame::Png)
    }

    // === Clipboard / Media / Location ===

    async fn pasteboard_set(&self, udid: &str, text: &str) -> Result<(), DeviceControlError>;
    async fn pasteboard_get(&self, udid: &str) -> Result<String, DeviceControlError>;
    async fn add_media(&self, udid: &str, paths: &[String]) -> Result<(), DeviceControlError>;
    async fn location_set(&self, udid: &str, lat: f64, lon: f64) -> Result<(), DeviceControlError>;
    async fn location_start(
        &self,
        udid: &str,
        points: &[(f64, f64)],
        speed_mps: Option<f64>,
    ) -> Result<(), DeviceControlError>;
    /// Stop simulating a location: cancel a route in progress and, where
    /// the backend can, hand the device back its own position.
    ///
    /// The second half is not everywhere. `simctl` and `devicectl` both
    /// have it; the Android emulator console has no inverse of `geo fix`
    /// and no real position to return to, so there it stops the walk and
    /// leaves the device where it stands. The table's cell for each kind
    /// says which.
    ///
    /// Neither backend can be asked "are you simulating now" — `devicectl`
    /// answers `cleared: true` with nothing running — so what a success
    /// reports is that the instruction was accepted, and no more.
    async fn location_clear(&self, udid: &str) -> Result<(), DeviceControlError>;

    // === Permissions (cross-platform `Permission` enum) ===

    async fn set_permission(
        &self,
        udid: &str,
        bundle_id: &str,
        permission: Permission,
        action: PermissionAction,
    ) -> Result<(), DeviceControlError>;

    // === Recording (state owned internally by impl, see IosDeviceControl) ===

    async fn start_recording(
        &self,
        udid: &str,
        output_path: &Path,
    ) -> Result<(), DeviceControlError>;
    async fn stop_recording(&self) -> Result<(), DeviceControlError>;

    /// The `simctl io … recordVideo` child this impl is holding, if any.
    ///
    /// Reads state this impl already owns; it starts nothing and stops
    /// nothing. It exists so a caller that must write the recording into
    /// a ledger can name the process it will later have to signal —
    /// without that, the only record of a running recording is a struct
    /// that dies with this process.
    ///
    /// Default `None`: an impl with no recording state has nothing to
    /// report, which is different from having a recording it declines to
    /// name.
    async fn recording_pid(&self) -> Option<u32> {
        None
    }

    // === A route from the device to this machine ===

    /// Let the app under test reach `127.0.0.1:<host_port>` on this
    /// machine by dialling `127.0.0.1:<device_port>` on the device.
    ///
    /// The device port comes first because that is the end the app
    /// dials, and it is the end that identifies the route later.
    ///
    /// What is opened outlives this call: it is not a process, and
    /// nothing here holds it. A caller that opens one owes a
    /// [`Self::reverse_port_remove`], and a caller that writes it into a
    /// ledger gives the next teardown the same ability.
    ///
    /// Since smix 10.2.0.
    async fn reverse_port(
        &self,
        udid: &str,
        device_port: u16,
        host_port: u16,
    ) -> Result<(), DeviceControlError>;

    /// Close a route opened by [`Self::reverse_port`], named by the port
    /// the device dials.
    ///
    /// Since smix 10.2.0.
    async fn reverse_port_remove(
        &self,
        udid: &str,
        device_port: u16,
    ) -> Result<(), DeviceControlError>;

    /// Turn the device's screen on, and answer once it is on.
    ///
    /// This lights the screen. It does **not** unlock: a device with a
    /// passcode keeps its keyguard, and a caller who needs past it has
    /// to get past it some other way. The name says what it does for
    /// that reason.
    ///
    /// Since smix 10.2.0.
    async fn wake(&self, udid: &str) -> Result<(), DeviceControlError>;

    /// Keep the screen on while the device is on a charger, or stop.
    ///
    /// Outlives the run that set it — it is a device setting, not a
    /// property of the session, and the same call with `false` is what
    /// puts it back.
    ///
    /// Since smix 10.2.0.
    async fn set_stay_awake(&self, udid: &str, on: bool) -> Result<(), DeviceControlError>;

    /// Lay the device so its motion sensor reads `orientation` as the way
    /// up, as if it had been turned by hand, so an activity that follows
    /// the sensor rather than the user's rotation turns too. Outlives the
    /// run: the next turn lays it again.
    ///
    /// Since smix 26.16.0.
    async fn lay_for_orientation(
        &self,
        _udid: &str,
        _orientation: smix_driver::Orientation,
    ) -> Result<(), DeviceControlError> {
        Err(DeviceControlError::non_zero_exit(
            "lay_for_orientation",
            -1,
            "this device has no motion sensor smix can set",
        ))
    }

    /// Which app is in front, or `None` when nothing is.
    ///
    /// `None` is an ordinary answer: a locked screen and a device still
    /// booting both have nothing resumed.
    ///
    /// Since smix 10.2.0.
    async fn frontmost_app(&self, udid: &str) -> Result<Option<Frontmost>, DeviceControlError>;

    /// Every crash the device has recorded, oldest first.
    ///
    /// An empty list means the device recorded none — the ordinary
    /// answer on a healthy run, and not a failure.
    ///
    /// Since smix 10.2.0.
    async fn crash_reports(&self, udid: &str) -> Result<Vec<CrashReport>, DeviceControlError>;
}

#[cfg(test)]
mod action_level_tests;
