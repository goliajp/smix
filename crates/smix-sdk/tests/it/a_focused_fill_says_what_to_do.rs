//! A fill that names no field, refused, must say what to do about it.
//!
//! `inputText: "..."` targets `_focused_`. When nothing can receive the
//! text, both platforms now refuse — but the refusal a caller reads was
//! `element not found: { focused }`, which names the runner's internal
//! spelling of the selector and tells nobody anything they can act on.
//! Android has answered exactly that for releases; iOS reached the same
//! answer in 7.1 by no longer claiming success it had no evidence for.
//!
//! Both ways out exist and neither is discoverable from that sentence:
//! name the field, or pass `--force-key-events` for a field the a11y
//! tree cannot address. Saying so once, above both drivers, is also the
//! reason this is not written into each of them — two copies of one
//! sentence is how the two Android gates' refusals drifted apart.

use smix_error::FailureCode;
use smix_sdk::focused_fill_refusal;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

fn not_found() -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: "element not found: { focused }".into(),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    })
}

#[test]
fn it_names_both_ways_out() {
    let f = focused_fill_refusal(not_found());
    let text = format!("{} {}", f.message, f.hint.clone().unwrap_or_default());
    assert!(
        text.contains("--force-key-events"),
        "the escape hatch for a field the tree cannot address: {text}"
    );
    assert!(
        text.contains("id:") || text.to_lowercase().contains("name the field"),
        "the ordinary way out is to name the field: {text}"
    );
}

#[test]
fn it_says_the_flag_skips_the_focus_question_on_ios_only() {
    // with the flag Android still types only into a focused editable
    // field; a hint that promised otherwise there would send a caller
    // to a flag that cannot help
    let hint = focused_fill_refusal(not_found()).hint.unwrap_or_default();
    assert!(hint.contains("on iOS"), "the iOS case is named: {hint}");
    assert!(
        hint.contains("On Android") && hint.contains("focused editable field is still needed"),
        "the Android case is worded on its own: {hint}"
    );
}

#[test]
fn it_names_the_option_as_the_caller_s_surface_spells_it() {
    for platform in [smix_driver::Platform::Ios, smix_driver::Platform::Android] {
        let f = smix_sdk::key_events_hint(
            focused_fill_refusal(not_found()),
            platform,
            Some("set forceKeyEvents"),
        );
        let hint = f.hint.unwrap_or_default();
        assert_eq!(hint.matches("tap it and set forceKeyEvents: ").count(), 1);
        assert_eq!(hint.matches("--force-key-events").count(), 0, "{hint}");
        assert!(hint.contains("On Android"), "{hint}");
    }
}

#[test]
fn it_keeps_the_code_a_caller_branches_on() {
    let f = focused_fill_refusal(not_found());
    assert_eq!(
        f.code,
        FailureCode::ElementNotFound,
        "enriching the wording must not move the code out from under a caller"
    );
}

#[test]
fn it_leaves_an_unrelated_failure_alone() {
    // A driver error from the same call is not this refusal, and
    // attaching this advice to it would send someone to look at their
    // selector while the runner is unreachable.
    let other = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: "runner unreachable".into(),
        ..FailureInit::caused_by(FailureCode::DriverError.usual_cause())
    });
    let f = focused_fill_refusal(other);
    assert!(
        !format!("{} {}", f.message, f.hint.clone().unwrap_or_default())
            .contains("--force-key-events"),
        "advice about focus attached to a transport failure"
    );
}
