//! A `POST /tap-by-id` that touched an element it saw and could not reach.

use smix_error::FailureCode;
use smix_runner_wire::{TapByIdAnswer, TapByIdSeen};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

/// The failure `answer` is when its last look found `id` and nothing was
/// pressed; `None` for any other answer, which keeps the reading it had
/// before the runner said what it saw.
pub(crate) fn not_hittable(id: &str, answer: &TapByIdAnswer) -> Option<ExpectationFailure> {
    if answer.ok || answer.seen != Some(TapByIdSeen::NotHittable) {
        return None;
    }
    let after = answer
        .looked_ms
        .map(|ms| format!(" after {ms} ms"))
        .unwrap_or_default();
    if answer.time_ran_out {
        return Some(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::NotVisible),
            message: format!(
                "tap_by_id: saw id=\"{id}\", nothing pressed: the time past the bound ran out{after}"
            ),
            hint: Some(
                "the runner stops a set time after the tap's timeout and presses nothing past \
                 it; a loaded machine makes each look slow. Give the tap a longer timeout"
                    .into(),
            ),
            ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
        }));
    }
    let scrolled = match answer.scroll {
        Some(scroll) if scroll.rounds > 0 => format!(
            ", still off the screen or covered after {} scroll rounds",
            scroll.rounds
        ),
        _ => String::new(),
    };
    Some(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::NotVisible),
        message: format!("tap_by_id: saw id=\"{id}\", not hittable{after}{scrolled}"),
        hint: Some(
            "the element is there and no touch reaches it: something covers it, it is still \
             moving in, or it is off the screen. Wait for it to come to rest or for what \
             covers it to go, or give the tap a longer timeout"
                .into(),
        ),
        ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
    }))
}

/// What a failure adds when the time past the bound ran out; empty when it
/// did not.
pub(crate) fn ran_out(answer: &TapByIdAnswer) -> String {
    if !answer.time_ran_out {
        return String::new();
    }
    let after = answer
        .looked_ms
        .map(|ms| format!(" after {ms} ms"))
        .unwrap_or_default();
    format!("; the time past the bound ran out{after}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(body: &str) -> TapByIdAnswer {
        serde_json::from_str(body).expect("an answer")
    }

    #[test]
    fn a_target_seen_and_not_hittable_is_not_visible() {
        let failure = not_hittable(
            "arrive-press",
            &answer(r#"{"ok":false,"lookedMs":5021,"seen":"not-hittable"}"#),
        )
        .expect("a failure");
        assert_eq!(failure.code, FailureCode::NotVisible);
        assert_eq!(
            failure.message,
            "tap_by_id: saw id=\"arrive-press\", not hittable after 5021 ms"
        );
        assert!(!failure.hint.unwrap_or_default().contains("spelling"));
    }

    #[test]
    fn the_rounds_scrolled_are_said() {
        let failure = not_hittable(
            "row-40",
            &answer(
                r#"{"ok":false,"lookedMs":9000,"scroll":{"rounds":8,"swipes":8,"ms":4400},"seen":"not-hittable"}"#,
            ),
        )
        .expect("a failure");
        assert!(
            failure.message.ends_with("after 8 scroll rounds"),
            "{}",
            failure.message
        );
    }

    #[test]
    fn nothing_seen_no_word_or_a_tap_keep_their_reading() {
        for body in [
            r#"{"ok":false,"seen":"nothing"}"#,
            r#"{"ok":false}"#,
            r#"{"ok":false,"seen":"raised"}"#,
            r#"{"ok":true,"seen":"not-hittable"}"#,
        ] {
            assert!(not_hittable("x", &answer(body)).is_none(), "{body}");
        }
    }
}
