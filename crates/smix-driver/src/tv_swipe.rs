//! A swipe the Apple TV runner refused, told to the entry that asked.
//!
//! Only the runner knows it is on a television — a driver holds a port,
//! not a device — so the refusal starts there, under a name. Here it is
//! given the sentence of the entry that sent the swipe.

use crate::{ExpectationFailure, RunnerTransportError};
pub use smix_input::tv_swipe::SwipeEntry;
use smix_input::tv_swipe::{
    SWIPE_ROUTE, TV_SWIPE_REFUSED, UNSUPPORTED_ON_PLATFORM, instead, refusal,
};

type Point = (f64, f64);

fn refused(e: &RunnerTransportError) -> bool {
    matches!(
        e,
        RunnerTransportError::RefusedNaming { endpoint, kind, .. }
            if endpoint == SWIPE_ROUTE && kind == UNSUPPORTED_ON_PLATFORM
    )
}

/// `e` as `entry` reads it: a television's refusal of the swipe from
/// `from` to `to` says what `entry` writes instead, and anything else is
/// returned as it came.
#[must_use]
pub fn swipe_refusal_for(
    e: RunnerTransportError,
    entry: SwipeEntry,
    from: Point,
    to: Point,
) -> RunnerTransportError {
    if !refused(&e) {
        return e;
    }
    RunnerTransportError::RefusedNaming {
        endpoint: SWIPE_ROUTE.to_string(),
        kind: UNSUPPORTED_ON_PLATFORM.to_string(),
        saw: refusal(entry, from, to),
    }
}

/// `failure` as `entry` reads it: see [`swipe_refusal_for`].
#[must_use]
pub fn swipe_failure_for(
    mut failure: ExpectationFailure,
    entry: SwipeEntry,
    from: Point,
    to: Point,
) -> ExpectationFailure {
    if failure.message == TV_SWIPE_REFUSED {
        failure.hint = Some(instead(entry, from, to));
    }
    failure
}
