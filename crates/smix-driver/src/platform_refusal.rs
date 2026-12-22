//! The failure of a verb the device's system has no way to do.

use crate::{ExpectationFailure, FailureCode, FailureInit, RunnerTransportError};
use smix_input::tv_swipe::UNSUPPORTED_ON_PLATFORM;

/// Refused in the platform table's words, by a driver that knows without
/// asking its runner.
pub(crate) fn refused(why: &str, instead: &str) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: why.to_string(),
        hint: Some(instead.to_string()),
        ..FailureInit::caused_by(smix_error::Cause::Flow)
    })
}

/// The failure of a call to `route`: the table's words where the runner
/// refused for its system, with what the runner said after the hint, and
/// `otherwise` for anything else.
pub(crate) fn told(
    e: RunnerTransportError,
    route: &str,
    (why, instead): (&str, &str),
    otherwise: impl FnOnce(RunnerTransportError) -> ExpectationFailure,
) -> ExpectationFailure {
    match &e {
        RunnerTransportError::RefusedNaming {
            endpoint,
            kind,
            saw,
        } if endpoint == route && kind == UNSUPPORTED_ON_PLATFORM => {
            refused(why, &format!("{instead} (the runner said: {saw})"))
        }
        _ => otherwise(e),
    }
}
