use serde_json::json;
use smix_error::{Cause, FailureCode};
use smix_runner_wire::ReadValue;
use smix_runner_wire::typed::{Held, TypedFacts, TypedRead};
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

#[test]
fn only_a_change_read_otherwise_stops_judging_the_screen() {
    let mut f = differs();
    assert!(f.judges_the_screen(), "an assertion with nothing read");
    f.read = Some(ReadValue::word("portrait"));
    assert!(
        !f.judges_the_screen(),
        "a change read back as another value"
    );
    let mut missed = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::TapMissed),
        message: "the touch landed on something else".into(),
        ..FailureInit::caused_by(FailureCode::TapMissed.usual_cause())
    });
    missed.read = Some(ReadValue::flag(false));
    assert!(missed.judges_the_screen(), "a missed tap that carries read");
    let typed = TypedRead::differs(TypedFacts {
        after: Some(Held::shown(5, false, Some("HELLO".into()))),
        typed_chars: 5,
        ..TypedFacts::default()
    });
    let mut field = differs();
    field.read = typed.read_value();
    field.typed = Some(typed);
    assert!(field.read.is_some(), "the field's reading is carried");
    assert!(field.judges_the_screen(), "a field that reads other text");
}
