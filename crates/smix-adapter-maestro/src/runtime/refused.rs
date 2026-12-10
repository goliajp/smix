use smix_sdk::ExpectationFailure;
use smix_sdk::tv_swipe::{SwipeEntry, swipe_failure_for};

/// A step this app driver cannot carry out, refused by name rather than
/// passed for something it never did.
pub(super) fn refused(message: impl Into<String>) -> ExpectationFailure {
    ExpectationFailure::new(smix_sdk::FailureInit {
        code: Some(smix_sdk::FailureCode::DriverError),
        message: message.into(),
        ..smix_sdk::FailureInit::caused_by(smix_sdk::FailureCode::DriverError.usual_cause())
    })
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
