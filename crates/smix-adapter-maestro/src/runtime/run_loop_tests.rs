use super::*;
use smix_sdk::Cause;

fn step_failure() -> RunError {
    refused::refused(Cause::Flow, "the step failed".to_string()).into()
}

/// A setting that could not be put back fails a run whose steps all
/// passed, and that failure is not the last step's.
#[test]
fn a_failure_putting_settings_back_belongs_to_no_step() {
    let unrestored = [(Cause::Host, "font scale stayed at 1.3".to_string())];
    let (result, after_the_steps) = ended(&unrestored, Ok(RunReport::default()));
    let said = result.expect_err("a setting left changed fails the run");
    assert!(said.to_string().contains("font scale stayed at 1.3"));
    assert!(after_the_steps);

    // a step's failure stays the step's, whatever happened afterwards
    let (result, after_the_steps) = ended(&unrestored, Err(step_failure()));
    assert!(result.is_err());
    assert!(!after_the_steps);
    let (result, after_the_steps) = ended(&[], Err(step_failure()));
    assert!(result.is_err());
    assert!(!after_the_steps);
    let (result, after_the_steps) = ended(&[], Ok(RunReport::default()));
    assert!(result.is_ok());
    assert!(!after_the_steps);
}

/// The run's failure carries the cause of the setting that was not put
/// back, and a step's failure keeps its own.
#[test]
fn a_setting_not_put_back_carries_its_own_cause() {
    let cause_of = |ran: Result<RunReport, RunError>| match ran {
        Err(RunError::Sdk(failure)) => failure.cause,
        Err(other) => panic!("no structured failure: {other}"),
        Ok(_) => panic!("the run passed"),
    };
    let unrestored = [
        (Cause::Host, "font scale stayed at 1.3".to_string()),
        (
            Cause::Smix,
            "putting the settings back panicked".to_string(),
        ),
    ];
    let (result, _) = ended(&unrestored, Ok(RunReport::default()));
    assert_eq!(cause_of(result), Cause::Host);
    let (result, _) = ended(&unrestored[1..], Ok(RunReport::default()));
    assert_eq!(cause_of(result), Cause::Smix);
    let (result, _) = ended(&unrestored, Err(step_failure()));
    assert_eq!(cause_of(result), Cause::Flow);
}
