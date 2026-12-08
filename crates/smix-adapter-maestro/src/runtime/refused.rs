use smix_sdk::tv_swipe::{SwipeEntry, swipe_failure_for};
use smix_sdk::{ExpectationFailure, SwipeDirection};

/// A step this app driver cannot carry out, refused by name rather than
/// passed for something it never did.
pub(super) fn refused(message: impl Into<String>) -> ExpectationFailure {
    ExpectationFailure::new(smix_sdk::FailureInit {
        code: Some(smix_sdk::FailureCode::DriverError),
        message: message.into(),
        ..Default::default()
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

/// A bare `scroll` is one swipe the other way from where it looks.
pub(super) fn scroll(
    sent: Result<(), ExpectationFailure>,
    looking: SwipeDirection,
) -> Result<(), ExpectationFailure> {
    let (from, to) = looking.opposite().finger_path();
    swipe(sent, from, to)
}
