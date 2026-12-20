use super::*;

/// The eight codes that say something about the screen, and the six
/// that say smix could not look. Named rather than counted: a code
/// moved from one side to the other has to be moved here too.
#[test]
fn a_verdict_is_about_the_screen_and_a_driver_failure_is_not() {
    let about_the_screen = [
        FailureCode::ElementNotFound,
        FailureCode::NotVisible,
        FailureCode::NotEnabled,
        FailureCode::Ambiguous,
        FailureCode::Timeout,
        FailureCode::AssertionFailed,
        FailureCode::TapMissed,
        FailureCode::CoordinateSpaceMismatch,
    ];
    let could_not_look = [
        FailureCode::AppNotRunning,
        FailureCode::SimulatorNotBooted,
        FailureCode::DriverError,
        FailureCode::CaptureBackpressure,
        FailureCode::AppNotInForeground,
        FailureCode::ScreenNotRead,
    ];
    for c in about_the_screen {
        assert!(c.judges_the_screen(), "{c:?} is a verdict about the screen");
    }
    for c in could_not_look {
        assert!(
            !c.judges_the_screen(),
            "{c:?} says smix could not look, not what it saw"
        );
    }
    assert_eq!(
        about_the_screen.len() + could_not_look.len(),
        FailureCode::ALL.len(),
        "every code is on one side or the other"
    );
}
