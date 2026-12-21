use serde_json::json;
use smix_error::{Cause, FailureCode};
use smix_runner_wire::ReadValue;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

fn differs() -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::AssertionFailed),
        message: "the orientation read back as portrait".into(),
        ..FailureInit::caused_by(Cause::Device)
    })
}

#[test]
fn a_failure_with_what_was_read_reads_back_the_same_value() {
    let mut f = differs();
    f.read = Some(ReadValue::of(json!({ "resumed": null, "front": "x" })));
    let said = serde_json::to_value(&f).expect("serializes");
    assert_eq!(
        said["read"],
        json!({ "resumed": null, "front": "x" }),
        "{said}"
    );
    let back: ExpectationFailure = serde_json::from_value(said).expect("reads back");
    assert_eq!(back.read, f.read);
}

#[test]
fn a_failure_with_nothing_read_has_no_read_key() {
    let said = serde_json::to_value(differs()).expect("serializes");
    assert!(
        !said.as_object().expect("an object").contains_key("read"),
        "{said}"
    );
}

#[test]
fn a_failure_written_before_read_existed_decodes_with_none() {
    let older = json!({
        "ok": false,
        "cause": "device",
        "code": "ASSERTION_FAILED",
        "message": "the orientation read back as portrait",
    });
    let back: ExpectationFailure = serde_json::from_value(older).expect("reads");
    assert_eq!(back.read, None);
}
