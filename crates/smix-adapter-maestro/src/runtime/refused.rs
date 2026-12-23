use smix_sdk::tv_swipe::{SwipeEntry, swipe_failure_for};
use smix_sdk::{Cause, ExpectationFailure};

/// A step that was not carried out, refused by name rather than passed for
/// something it never did; `cause` says whose failure the refusal is.
pub(super) fn refused(cause: Cause, message: impl Into<String>) -> ExpectationFailure {
    ExpectationFailure::new(smix_sdk::FailureInit {
        code: Some(smix_sdk::FailureCode::DriverError),
        message: message.into(),
        ..smix_sdk::FailureInit::caused_by(cause)
    })
}

/// A step this app driver has no way to carry out: the flow asked a
/// backend for something it does not have.
pub(super) fn cannot(message: impl Into<String>) -> ExpectationFailure {
    refused(Cause::Flow, message)
}

/// A gesture at a place, on a backend that only acts on elements.
pub(super) fn no_place_gesture(verb: &str, gesture: &str) -> ExpectationFailure {
    cannot(format!(
        "{verb}: this App has no coordinate {gesture}. The verb resolved a place and there is \
         nothing here to act on it with."
    ))
}

type Point = (f64, f64);

/// A flow's swipe on an Apple TV: the refusal names the flow step to write.
pub(super) fn swipe(
    sent: Result<(), ExpectationFailure>,
    from: Point,
    to: Point,
) -> Result<(), ExpectationFailure> {
    sent.map_err(|e| swipe_failure_for(e, SwipeEntry::Flow, from, to))
}
