//! Which step a failure names, and what a step's record says it read back.

use super::*;

fn sdk_failure(message: &str) -> RunError {
    RunError::Sdk(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::NotVisible),
        message: message.into(),
        ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
    }))
}

#[test]
fn a_failure_says_which_step_and_which_verb() {
    let step = Step::Back(Default::default());
    let err = attribute_to_step(sdk_failure("not visible — { id=\"x\" }"), 3, &step, "back");
    let RunError::Sdk(f) = err else {
        panic!("the variant must be preserved");
    };
    assert!(
        f.message.starts_with("step 3 (back): "),
        "got {}",
        f.message
    );
    assert!(
        f.message.contains("not visible"),
        "the original message must survive: {}",
        f.message
    );
}

#[test]
fn a_subflow_step_does_not_attribute_over_its_inner_step() {
    // The inner loop already named the step that failed. Naming the
    // runFlow as well would produce `step 5 (runFlow): step 3
    // (tapOn): …` and point at a step that did nothing wrong.
    let inner = sdk_failure("step 3 (tapOn): not visible");
    let step = Step::RunFlow("sub.yaml".into());
    let RunError::Sdk(f) = attribute_to_step(inner, 5, &step, "runFlow") else {
        panic!("the variant must be preserved");
    };
    assert_eq!(f.message, "step 3 (tapOn): not visible");
}

#[test]
fn a_message_that_happens_to_begin_with_step_is_still_attributed() {
    // The rule is which step kind it is, not what the text looks
    // like. An app whose own copy starts with "step " must not
    // silently lose its attribution.
    let step = Step::Back(Default::default());
    let RunError::Sdk(f) =
        attribute_to_step(sdk_failure("step counter not visible"), 7, &step, "back")
    else {
        panic!("the variant must be preserved");
    };
    assert_eq!(f.message, "step 7 (back): step counter not visible");
}

fn back_failure(code: FailureCode) -> Result<RunStepReport, RunError> {
    Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
        code: Some(code),
        message: "back".into(),
        ..FailureInit::caused_by(code.usual_cause())
    })))
}

#[test]
fn an_optional_back_skips_a_screen_that_never_moved_and_nothing_else() {
    let optional = crate::BlockOptions {
        label: None,
        optional: true,
    };
    assert!(matches!(
        block_outcome("back", &optional, back_failure(FailureCode::Timeout)),
        Ok(RunStepReport::Skipped { .. })
    ));
    // smix could not read what the key did: not a judgement to skip
    assert!(block_outcome("back", &optional, back_failure(FailureCode::DriverError)).is_err());
    assert!(
        block_outcome(
            "back",
            &crate::BlockOptions::default(),
            back_failure(FailureCode::Timeout)
        )
        .is_err()
    );
}

#[test]
fn a_step_that_set_something_writes_what_read_back_into_its_record() {
    let read = crate::SettingReadBack {
        setting: "textSize".into(),
        not_verified: Some(smix_driver::looked::Unverified::differs(
            smix_sdk::Cause::Device,
            smix_runner_wire::ReadValue::word("1.0"),
            "textSize was set to \"1.15\" and reads back \"1.0\"",
        )),
    };
    let mut record = serde_json::json!({});
    RunStepReport::Set(vec![read.clone()]).write_into(&mut record);
    assert_eq!(record["outcome"], "ok");
    assert_eq!(record["readBack"], serde_json::json!([read.to_json()]));
    assert_eq!(record["readBack"][0]["verified"], false);

    let mut other = serde_json::json!({});
    RunStepReport::Ok.write_into(&mut other);
    assert!(other.get("readBack").is_none(), "{other}");
}

#[test]
fn an_authoring_error_is_left_alone() {
    // It names its own cause and carries no message field to write
    // into; the stderr line gives it its step.
    let step = Step::Back(Default::default());
    let err = attribute_to_step(
        RunError::UnknownDirection("nope".into()),
        2,
        &step,
        "scrollUntilVisible",
    );
    assert!(matches!(err, RunError::UnknownDirection(k) if k == "nope"));
}
