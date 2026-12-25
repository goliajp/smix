//! A device-control failure in the shape a flow author reads.

use smix_error::{Cause, FailureCode};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use smix_simctl::DeviceControlError;

/// Map a device-control failure into the AI-readable failure shape.
/// Public because it IS the contract between the simctl layer's typed
/// errors and what a flow author sees.
pub fn simctl_to_failure(e: DeviceControlError) -> ExpectationFailure {
    let (code, cause, hint) = match &e {
        DeviceControlError::AppNotInstalled { .. } => (
            FailureCode::AppNotRunning,
            FailureCode::AppNotRunning.usual_cause(),
            Some(
                "install the app first: `smix sim install --device <device> \
                 /path/to/YourApp.app` — or fix the flow's `appId:`"
                    .into(),
            ),
        ),
        DeviceControlError::DeviceLocked { .. } => (
            FailureCode::AppNotRunning,
            Cause::Device,
            Some(
                "boot it with `smix sim boot --device <device> --unlock-pin <pin>` (or \
                 SMIX_UNLOCK_PIN), or enter its PIN, and run again"
                    .into(),
            ),
        ),
        // the device has not finished starting, or is not unlocked: its own
        // state, not the app's
        DeviceControlError::DeviceStarting { .. } | DeviceControlError::LockUnread { .. } => {
            (FailureCode::AppNotRunning, Cause::Device, None)
        }
        DeviceControlError::ServiceNotUp { .. } => (FailureCode::DriverError, Cause::Device, None),
        DeviceControlError::NoLauncher { .. } => (
            FailureCode::AppNotRunning,
            FailureCode::AppNotRunning.usual_cause(),
            None,
        ),
        // a dump without the activity table fits an app with no activities
        // as well as a cut-short answer of the package manager
        DeviceControlError::LauncherTableAbsent { .. } => {
            (FailureCode::AppNotRunning, Cause::Unknown, None)
        }
        DeviceControlError::Spawn(_) => (
            FailureCode::DriverError,
            Cause::Host,
            Some("xcrun not found — install Xcode command-line tools".into()),
        ),
        DeviceControlError::Refused(refused) => (
            FailureCode::DriverError,
            smix_target::registration::refusal_cause(refused),
            None,
        ),
        DeviceControlError::NonZeroExit { .. } => (
            FailureCode::DriverError,
            Cause::Unknown,
            Some(
                "the tool's exit status and output above are all that is known; \
                 they were not read for whose failure this is"
                    .into(),
            ),
        ),
        DeviceControlError::Malformed { .. } => (
            FailureCode::DriverError,
            FailureCode::DriverError.usual_cause(),
            None,
        ),
        // refused before sending, from what the flow asked and the kind
        // of device alone: the flow is what has to change
        DeviceControlError::NotForThisKind { .. } => (
            FailureCode::DriverError,
            Cause::Flow,
            Some("nothing was sent to the device; change the step for this kind of device".into()),
        ),
        DeviceControlError::OptInMissing { .. } => (
            FailureCode::DriverError,
            Cause::Flow,
            Some("nothing was sent to the device".into()),
        ),
        // the registry is a file of this machine
        DeviceControlError::OptInUnread { .. } => (FailureCode::DriverError, Cause::Host, None),
        DeviceControlError::Timeout { ms, .. } => (
            FailureCode::Timeout,
            Cause::Host,
            Some(format!("subprocess timeout after {ms}ms")),
        ),
        DeviceControlError::CaptureBackpressure { retry_after } => (
            // Its own code, because "not now, try again shortly" and
            // "something is broken" want opposite responses from a
            // caller — and only one of them is a defect. The window
            // stays in the hint for the person reading; nothing should
            // have to parse it back out.
            FailureCode::CaptureBackpressure,
            FailureCode::CaptureBackpressure.usual_cause(),
            Some(format!(
                "screenshot pacer circuit open — SimRenderServer under load; retry after {}ms",
                retry_after.as_millis()
            )),
        ),
        // DeviceControlError is #[non_exhaustive]; a new variant
        // arriving from a future patch falls through here as a generic
        // driver error until we augment this map.
        _ => (
            FailureCode::DriverError,
            FailureCode::DriverError.usual_cause(),
            None,
        ),
    };
    ExpectationFailure::new(FailureInit {
        code: Some(code),
        message: format!("{e}"),
        hint,
        ..FailureInit::caused_by(cause)
    })
}
