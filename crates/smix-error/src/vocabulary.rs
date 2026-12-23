use super::*;

/// A new `FailureCode` must not compile until it has been thought
/// about everywhere.
///
/// This match is exhaustive on purpose and lives inside the crate on
/// purpose: `#[non_exhaustive]` makes an outside `match` accept
/// anything, so the guard that used to sit in
/// `tests/it/sdk_failure_code_parity.rs` would have started passing for
/// every future variant. Adding a code should break this line, then
/// the wire-string arm below it, then the three SDK declarations the
/// parity test reads, then the errors guide.
#[test]
fn the_vocabulary_is_pinned() {
    let every = FailureCode::ALL;
    for &code in every {
        match code {
            FailureCode::ElementNotFound
            | FailureCode::NotVisible
            | FailureCode::NotEnabled
            | FailureCode::Ambiguous
            | FailureCode::Timeout
            | FailureCode::AssertionFailed
            | FailureCode::AppNotRunning
            | FailureCode::SimulatorNotBooted
            | FailureCode::TapMissed
            | FailureCode::CoordinateSpaceMismatch
            | FailureCode::DriverError
            | FailureCode::CaptureBackpressure
            | FailureCode::AppNotInForeground
            | FailureCode::ScreenNotRead => {}
        }
        // Every code renders as a wire string, and a code whose
        // string nobody wrote would reach a consumer as whatever
        // the formatter defaults to.
        assert_eq!(serde_json::to_value(code).unwrap(), code.as_str());
    }
    assert_eq!(
        every.len(),
        14,
        "counted off the list above, not remembered"
    );
}
