//! A device-control failure in the shape a flow author reads.

use smix_error::FailureCode;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use smix_simctl::DeviceControlError;

/// Map a device-control failure into the AI-readable failure shape.
/// Public because it IS the contract between the simctl layer's typed
/// errors and what a flow author sees.
pub fn simctl_to_failure(e: DeviceControlError) -> ExpectationFailure {
    let (code, hint) = match &e {
        DeviceControlError::AppNotInstalled { .. } => (
            FailureCode::AppNotRunning,
            Some(
                "install the app first: `smix sim install --device <device> \
                 /path/to/YourApp.app` — or fix the flow's `appId:`"
                    .into(),
            ),
        ),
        DeviceControlError::DeviceLocked { .. } => (
            FailureCode::AppNotRunning,
            Some(
                "boot it with `smix sim boot --device <device> --unlock-pin <pin>` (or \
                 SMIX_UNLOCK_PIN), or enter its PIN, and run again"
                    .into(),
            ),
        ),
        DeviceControlError::NoLauncher { .. } => (FailureCode::AppNotRunning, None),
        DeviceControlError::Spawn(_) => (
            FailureCode::DriverError,
            Some("xcrun not found — install Xcode command-line tools".into()),
        ),
        DeviceControlError::NonZeroExit { .. } => (FailureCode::DriverError, None),
        DeviceControlError::Malformed { .. } => (FailureCode::DriverError, None),
        DeviceControlError::Timeout { ms, .. } => (
            FailureCode::Timeout,
            Some(format!("subprocess timeout after {ms}ms")),
        ),
        DeviceControlError::CaptureBackpressure { retry_after } => (
            // Its own code, because "not now, try again shortly" and
            // "something is broken" want opposite responses from a
            // caller — and only one of them is a defect. The window
            // stays in the hint for the person reading; nothing should
            // have to parse it back out.
            FailureCode::CaptureBackpressure,
            Some(format!(
                "screenshot pacer circuit open — SimRenderServer under load; retry after {}ms",
                retry_after.as_millis()
            )),
        ),
        // DeviceControlError is #[non_exhaustive]; a new variant
        // arriving from a future patch falls through here as a generic
        // driver error until we augment this map.
        _ => (FailureCode::DriverError, None),
    };
    ExpectationFailure::new(FailureInit {
        code: Some(code),
        message: format!("{e}"),
        hint,
        ..Default::default()
    })
}
