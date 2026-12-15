use super::super::changes;
use super::*;

fn printed(outcome: &Outcome) -> String {
    serde_json::to_string(outcome).expect("a result serializes")
}

#[test]
fn a_verified_result_has_no_reason_and_nulls_where_nothing_was_read() {
    let said = printed(&changes::TAP.done(None, Verified::read_in_a_test()));
    assert_eq!(
        said,
        r#"{"ok":true,"device":null,"verb":"tap","before":null,"after":null,"verified":true,"why":null,"readOutcome":"matched"}"#
    );
}

#[test]
fn an_unread_change_gives_the_table_s_reason() {
    let device = Device {
        id: "emulator-5998".into(),
        kind: DeviceKind::Emulator,
    };
    let said = printed(&changes::SWIPE.done(Some(device)));
    assert_eq!(
        said,
        r#"{"ok":true,"device":{"id":"emulator-5998","kind":"emulator"},"verb":"swipe","before":null,"after":null,"verified":false,"why":"a swipe names no target to read back","readOutcome":"unread"}"#
    );
    let said = printed(&changes::PRESS_KEY.unread(None));
    assert!(said.contains(r#""verified":false,"why":"a device button, a key on Android"#));
    let said = printed(&changes::PRESS_KEY.read(None, Verified::read_in_a_test()));
    assert!(
        said.ends_with(r#""verified":true,"why":null,"readOutcome":"matched"}"#),
        "{said}"
    );
}

#[test]
fn unread_and_differs_print_their_own_outcomes() {
    use smix_runner_wire::ReadValue;

    let why = "reads back at 800x600 dp";
    let differs = Verified::differs(
        Cause::Device,
        ReadValue::of(serde_json::json!({ "widthDp": 400 })),
        why,
    );
    let cases = [
        (
            differs,
            r#"{"ok":true,"device":null,"verb":"window-size","before":{"widthDp":400},"after":{"read":"runner-set-value","widthDp":800},"verified":false,"why":"reads back at 800x600 dp","readOutcome":"differs"}"#,
        ),
        (
            Verified::unread(why),
            r#"{"ok":true,"device":null,"verb":"window-size","before":{"widthDp":400},"after":{"read":"runner-set-value","widthDp":800},"verified":false,"why":"reads back at 800x600 dp","readOutcome":"unread"}"#,
        ),
    ];
    for (verified, expected) in cases {
        let read = changes::WINDOW_SIZE
            .done(None, verified)
            .before(&crate::outcome::fields!({ "widthDp": 400 }))
            .after(&crate::outcome::fields!({ "widthDp": 800 }));
        assert_eq!(printed(&read), expected);
    }
}

#[test]
fn a_failure_is_never_verified() {
    let failed = changes::SIM_BOOT
        .done(None, Verified::read_in_a_test())
        .failed(Cause::Device, "the device went offline".into());
    let said = printed(&failed);
    assert!(
        said.starts_with(r#"{"ok":false,"cause":"device","device":null,"#),
        "{said}"
    );
    assert!(
        said.ends_with(
            r#""verified":false,"why":"the device went offline","readOutcome":"unread"}"#
        ),
        "{said}"
    );
}

#[test]
fn printing_records_a_code_for_the_successful_result_only() {
    use smix_runner_wire::ReadValue;
    use std::process::ExitCode;

    let differs = || Verified::differs(Cause::Device, ReadValue::flag(true), "x");
    let code_of = |verified: &Verified| u8::from(verified.read_outcome() == ReadOutcome::Differs);
    let asked = ExitAsked::new();
    changes::WINDOW_SIZE
        .done(None, differs())
        .print_asking(&asked, code_of);
    assert_eq!(asked.exit(ExitCode::SUCCESS), ExitCode::from(1));

    let asked = ExitAsked::new();
    changes::WINDOW_SIZE
        .done(None, differs())
        .failed(Cause::Device, "x".into())
        .print_asking(&asked, |_| 1);
    assert_eq!(asked.exit(ExitCode::SUCCESS), ExitCode::SUCCESS);
}

#[test]
fn unverified_text_uses_the_words_unless_the_command_already_noted_it() {
    use smix_runner_wire::ReadValue;

    let differs = || Verified::differs(Cause::Device, ReadValue::flag(true), "x");
    let text = |read| changes::WINDOW_SIZE.done(None, read);
    assert_eq!(
        text(differs()).text_line().as_deref(),
        Some("  not verified: x")
    );
    assert_eq!(
        text(Verified::unread("x")).text_line().as_deref(),
        Some("  not verified: x")
    );
    assert_eq!(text(Verified::read_in_a_test()).text_line(), None);
    assert_eq!(text(differs()).noted().text_line(), None);
}

#[test]
fn a_command_s_own_fields_sit_beside_the_result_s() {
    let said = printed(
        &changes::MIGRATE
            .done(None)
            .with(&crate::outcome::fields!({ "warnings": ["one"] })),
    );
    assert!(
        said.starts_with(r#"{"ok":true,"device":null,"verb":"migrate","#),
        "{said}"
    );
    assert!(
        said.ends_with(r#"not by reading a device","readOutcome":"unread","warnings":["one"]}"#),
        "{said}"
    );
}

#[test]
#[should_panic(expected = "named `verified`, which the result has")]
fn an_own_field_cannot_take_a_result_field_s_name() {
    let _ = changes::MIGRATE
        .done(None)
        .with(&crate::outcome::fields!({ "verified": true }));
}

/// An empty reason used to end the command in a panic, after it had
/// acted and before it printed; the reason is an error's words at
/// several places, and those are not always there.
#[test]
fn a_no_without_a_reason_still_ends_in_a_result_that_says_so() {
    let said =
        serde_json::to_string(&changes::TAP.done(None, Verified::unread("  "))).expect("a result");
    assert!(
        said.contains(r#""verified":false,"why":"what was read to tell gave no reason"#),
        "{said}"
    );
    let failed = changes::TAP
        .done(None, Verified::unread("x"))
        .failed(Cause::Unknown, String::new());
    let said = serde_json::to_string(&failed).expect("a result");
    assert!(
        said.contains(r#""ok":false"#) && said.contains("gave no reason"),
        "{said}"
    );
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a result is printed by the command it names")]
fn a_result_printed_under_another_command_is_refused() {
    printed_by_its_command(Some("sim boot"), "tap");
}

#[test]
fn a_result_is_printed_by_its_own_command_or_where_no_command_line_was_read() {
    printed_by_its_command(Some("tap"), "tap");
    printed_by_its_command(None, "tap");
}

#[test]
#[should_panic(expected = "not written as an empty object")]
fn a_state_with_nothing_in_it_is_refused() {
    let _ = changes::TAP
        .done(None, Verified::read_in_a_test())
        .after(&crate::outcome::fields!({}));
}
