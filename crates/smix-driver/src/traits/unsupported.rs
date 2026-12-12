//! Failures for actions a driver does not support.

use smix_error::FailureCode;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

pub(super) fn at_coordinate(method: &str, gesture: &str) -> ExpectationFailure {
    action(format!(
        "{method}: this driver has no coordinate {gesture}. The caller resolved a point \
         and there is no way to act on it here."
    ))
}

pub(super) fn action(message: String) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message,
        ..FailureInit::caused_by(smix_error::Cause::Flow)
    })
}
