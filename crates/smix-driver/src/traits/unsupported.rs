//! Failures for actions a driver does not support.

use smix_error::FailureCode;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

fn at_coordinate(method: &str, gesture: &str) -> ExpectationFailure {
    action(format!(
        "{method}: this driver has no coordinate {gesture}. The caller resolved a point \
         and there is no way to act on it here."
    ))
}

pub(super) fn double_tap() -> ExpectationFailure {
    at_coordinate("double_tap_at_norm_coord", "double-tap")
}

pub(super) fn long_press() -> ExpectationFailure {
    at_coordinate("long_press_at_norm_coord", "long press")
}

pub(super) fn no_crown() -> ExpectationFailure {
    action(
        "rotateCrown: this device has no Digital Crown; only an Apple Watch or Apple Vision Pro \
         has one"
            .into(),
    )
}

pub(super) fn action(message: String) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message,
        ..FailureInit::caused_by(smix_error::Cause::Flow)
    })
}
