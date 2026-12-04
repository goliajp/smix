//! `simctl terminate` asked to end an app that is not running.
//!
//! simctl answers an app that is installed and stopped, and one that was
//! never installed, the same way: exit 3, `NSPOSIXErrorDomain` code 3,
//! "found nothing to terminate". Either way nothing of that app is
//! running afterwards, which is what terminate is for, so that answer is
//! done. Every other failure — the device shut down (exit 149, a
//! `CoreSimulator.SimError` 405), the device gone, simctl not starting —
//! is a terminate that did not happen and stays an error.

use crate::DeviceControlError;

const NOTHING_TO_TERMINATE: &str = "found nothing to terminate";

/// `Ok` when `err` is simctl saying the app was not running.
pub(crate) fn not_running_is_done(err: DeviceControlError) -> Result<(), DeviceControlError> {
    match &err {
        DeviceControlError::NonZeroExit {
            code: 3, stderr, ..
        } if stderr.contains(NOTHING_TO_TERMINATE) => Ok(()),
        _ => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exited(code: i32, stderr: &str) -> DeviceControlError {
        DeviceControlError::NonZeroExit {
            subcommand: "terminate".into(),
            argv: vec!["xcrun".into(), "simctl".into(), "terminate".into()],
            code,
            stderr: stderr.into(),
            wall_ms: 0,
        }
    }

    // simctl's answers on an iOS 26 simulator, 2026-12-04, word for word
    const NOT_RUNNING: &str = "An error was encountered processing the command \
        (domain=NSPOSIXErrorDomain, code=3):\nSimulator device failed to terminate \
        com.apple.Preferences.\nfound nothing to terminate\nUnderlying error \
        (domain=NSPOSIXErrorDomain, code=3):\n\tThe request to terminate \
        \"com.apple.Preferences\" failed. found nothing to terminate\n\tfound nothing to terminate";
    const SHUT_DOWN: &str = "An error was encountered processing the command \
        (domain=com.apple.CoreSimulator.SimError, code=405):\nUnable to lookup in current \
        state: Shutdown";

    #[test]
    fn an_app_that_was_not_running_is_done() {
        assert!(not_running_is_done(exited(3, NOT_RUNNING)).is_ok());
    }

    #[test]
    fn a_device_that_is_shut_down_is_an_error() {
        let err = not_running_is_done(exited(149, SHUT_DOWN))
            .expect_err("a terminate on a shut-down device did not happen");
        assert!(err.to_string().contains("Shutdown"), "{err}");
    }

    #[test]
    fn the_words_alone_under_another_exit_are_an_error() {
        assert!(not_running_is_done(exited(1, NOT_RUNNING)).is_err());
    }

    #[test]
    fn exit_3_without_the_words_is_an_error() {
        assert!(not_running_is_done(exited(3, "something else")).is_err());
    }

    #[test]
    fn a_spawn_failure_is_an_error() {
        let spawn = DeviceControlError::Spawn(std::io::Error::other("no xcrun"));
        assert!(not_running_is_done(spawn).is_err());
    }
}
