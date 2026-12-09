use super::*;

fn step_failure() -> RunError {
    refused::refused("the step failed".to_string()).into()
}

/// A setting that could not be put back fails a run whose steps all
/// passed, and that failure is not the last step's.
#[test]
fn a_failure_putting_settings_back_belongs_to_no_step() {
    let unrestored = ["font scale stayed at 1.3".to_string()];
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
