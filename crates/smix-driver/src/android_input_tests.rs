use super::*;
use smix_runner_client::typed_answer::NO_FOCUSED_FIELD;

fn refused(kind: &str) -> RunnerTransportError {
    RunnerTransportError::RefusedNaming {
        endpoint: "/input-text".into(),
        kind: kind.into(),
        saw: "the window stack".into(),
    }
}

#[test]
fn no_launcher_is_an_app_that_cannot_run() {
    assert_eq!(
        foreground_failure(&refused("no_launcher")).code,
        FailureCode::AppNotRunning
    );
    assert_eq!(
        foreground_failure(&refused(NO_FOCUSED_FIELD)).code,
        FailureCode::DriverError
    );
}

#[test]
fn nothing_focused_is_nothing_to_type_into() {
    assert_eq!(
        focused_input_failure(&refused(NO_FOCUSED_FIELD)).code,
        FailureCode::ElementNotFound
    );
}

#[test]
fn a_field_that_took_the_wrong_text_stays_a_driver_error() {
    assert_eq!(
        focused_input_failure(&refused("text_mismatch")).code,
        FailureCode::DriverError
    );
}
