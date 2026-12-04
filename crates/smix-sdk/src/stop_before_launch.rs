//! Ending the app before `launchApp` starts it again.
//!
//! The stop used to be `let _ =`: a device that had shut down, a serial
//! adb no longer knew, anything at all read as "the app was not running"
//! and the launch went ahead on whatever was left. The backends now
//! answer an app that was not running as done (simctl's "found nothing to
//! terminate"; `am force-stop` exits 0 for it), so what still comes back
//! is a stop that did not happen.
//!
//! A physical iPhone cannot end an app by its bundle id at all. There the
//! launch goes ahead and says the stop was not done, instead of failing
//! every `launchApp` on a phone or staying quiet about it.

use crate::device_control::DeviceControl;
use crate::devicectl_device::refused;
use smix_simctl::DeviceControlError;

/// End `bundle_id` on `udid`. `Ok(Some(note))` when this device refuses to
/// by name, with the note for the caller; `Err` when it could and did not.
pub(crate) async fn stop_before_launch(
    device: &dyn DeviceControl,
    udid: &str,
    bundle_id: &str,
) -> Result<Option<String>, DeviceControlError> {
    match device.terminate(udid, bundle_id).await {
        Ok(()) => Ok(None),
        Err(e) if is_refusal(&e) => Ok(Some(format!(
            "launchApp: {bundle_id} was not stopped before the launch; if it was running \
             it carries on as it was. {e}"
        ))),
        Err(e) => Err(e),
    }
}

/// The physical-device backend's own refusal, compared whole: any other
/// failure that happens to share some words is still a failure.
fn is_refusal(e: &DeviceControlError) -> bool {
    e.to_string() == refused("terminate").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_physical_refusal_is_recognised() {
        assert!(is_refusal(&refused("terminate")));
    }

    #[test]
    fn another_actions_refusal_is_not() {
        assert!(!is_refusal(&refused("set_animations_quiet")));
    }

    #[test]
    fn a_failure_quoting_the_refusal_is_not() {
        let quoted = DeviceControlError::non_zero_exit(
            "terminate",
            1,
            refused("terminate").to_string().as_str(),
        );
        assert!(!is_refusal(&quoted));
    }
}
