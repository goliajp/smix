//! A `POST /tap-by-id` that touched an element it saw and could not reach.

use smix_error::FailureCode;
use smix_runner_wire::{TapByIdAnswer, TapByIdFailed, TapByIdSeen};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit, WhyUntouched};

/// What to do about a tap whose time past the bound ran out.
pub(crate) const RAN_OUT_HINT: &str = "the runner stops a set time after the tap's timeout and \
     presses nothing past it; a loaded machine makes each look slow. Give the tap a longer \
     timeout";

/// What to do about a tap whose target was still moving from the runner's
/// swipes when the looks ended.
const STILL_MOVING_HINT: &str = "the element is there, and the screen was still moving from the \
     runner's swipes: a touch then stops the movement and presses nothing, so none was sent. \
     Give the tap a longer timeout, or scroll the element into view in a step of its own first";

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
            hint: Some(RAN_OUT_HINT.into()),
            ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
        })
        .sent_no_touch(WhyUntouched::OutOfReach));
    }
    if answer.still_moving {
        let swiped = match answer.scroll {
            Some(scroll) if scroll.rounds > 0 => format!(", from {} scroll rounds", scroll.rounds),
            _ => String::new(),
        };
        return Some(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::NotVisible),
            message: format!(
                "tap_by_id: saw id=\"{id}\", nothing pressed: it was still moving{after}{swiped}"
            ),
            hint: Some(STILL_MOVING_HINT.into()),
            ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
        })
        .sent_no_touch(WhyUntouched::StillMoving));
    }
    let scrolled = match answer.scroll {
        Some(scroll) if scroll.rounds > 0 => format!(
            ", still off the screen or covered after {} scroll rounds",
            scroll.rounds
        ),
        _ => String::new(),
    };
    Some(
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::NotVisible),
            message: format!("tap_by_id: saw id=\"{id}\", not hittable{after}{scrolled}"),
            hint: Some(
                "the element is there and no touch reaches it: something covers it, it is still \
             moving in, or it is off the screen. Wait for it to come to rest or for what \
             covers it to go, or give the tap a longer timeout"
                    .into(),
            ),
            ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
        })
        .sent_no_touch(WhyUntouched::OutOfReach),
    )
}

/// The failure `answer` is when the time past the bound ran out before any
/// look was read: nothing was pressed and nothing is known of the element.
/// Only a runner that says `timeRanOut` can say this; an `ok:false` without
/// `seen` or `timeRanOut` cannot be told apart from an older runner's "not
/// found", so it keeps that reading.
pub(crate) fn not_read(id: &str, answer: &TapByIdAnswer) -> Option<ExpectationFailure> {
    if answer.ok || answer.seen.is_some() || !answer.time_ran_out {
        return None;
    }
    let after = answer
        .looked_ms
        .map(|ms| format!(" after {ms} ms"))
        .unwrap_or_default();
    Some(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ScreenNotRead),
        message: format!(
            "tap_by_id: could not tell whether id=\"{id}\" is there, nothing pressed: the time \
             past the bound ran out{after} before a look was read"
        ),
        hint: Some(RAN_OUT_HINT.into()),
        ..FailureInit::caused_by(FailureCode::ScreenNotRead.usual_cause())
    }))
}

/// The failure `answer` is when the runner itself failed: nothing is known of
/// the element, or a touch was sent and may have gone in.
fn runner_failed(id: &str, answer: &TapByIdAnswer) -> Option<ExpectationFailure> {
    let failed = answer.failed.filter(|_| !answer.ok)?;
    let (what, hint, unread) = match failed {
        TapByIdFailed::Press => (
            "the press was sent and did not end well, so it may have gone in",
            "look at the screen before pressing again; the runner's log says what it met",
            None,
        ),
        TapByIdFailed::Place => (
            "the element was found and where it stands was not read, nothing pressed",
            "the runner's log says what it met; the element may have gone at that moment",
            Some(1),
        ),
        TapByIdFailed::Look => (
            "the runner's look for the element failed, nothing pressed",
            "the runner's log says what it met; `smix runner cycle` starts it anew",
            Some(1),
        ),
        _ => (
            "the runner failed in a way this smix does not know, so a press may have gone in",
            "look at the screen before pressing again; the runner may be newer than this smix",
            None,
        ),
    };
    let mut failure = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: format!("tap_by_id: id=\"{id}\": {what}"),
        hint: Some(hint.into()),
        ..FailureInit::caused_by(smix_error::Cause::Unknown)
    });
    failure.unread_looks = unread;
    Some(failure)
}

/// The failure an `ok:false` answer is when it says what was seen, that
/// nothing was read or what failed; `None` keeps the reading of an answer
/// that says none of these.
pub(crate) fn refused(id: &str, answer: &TapByIdAnswer) -> Option<ExpectationFailure> {
    runner_failed(id, answer)
        .or_else(|| not_hittable(id, answer))
        .or_else(|| not_read(id, answer))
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

    #[test]
    fn a_time_run_out_before_any_look_was_read_is_not_read() {
        let failure = not_read(
            "arrive-press",
            &answer(r#"{"ok":false,"lookedMs":19100,"timeRanOut":true}"#),
        )
        .expect("a failure");
        assert_eq!(failure.code, FailureCode::ScreenNotRead);
        assert!(
            failure.message.contains("after 19100 ms"),
            "{}",
            failure.message
        );
        assert_eq!(
            refused("arrive-press", &answer(r#"{"ok":false,"timeRanOut":true}"#)).map(|f| f.code),
            Some(FailureCode::ScreenNotRead)
        );
    }

    #[test]
    fn what_the_runner_failed_at_is_no_word_on_the_element() {
        // only where no touch was sent may the tap be asked for again
        for (word, said, again) in [
            ("press", "may have gone in", None),
            ("place", "nothing pressed", Some(1)),
            ("look", "nothing pressed", Some(1)),
            ("later-word", "may have gone in", None),
        ] {
            let body = format!(r#"{{"ok":false,"failed":"{word}"}}"#);
            let failure = refused("pay", &answer(&body)).expect("a failure");
            assert_eq!(failure.code, FailureCode::DriverError, "{word}");
            assert!(failure.message.contains(said), "{}", failure.message);
            assert!(failure.untouched.is_none(), "{word}");
            assert_eq!(failure.unread_looks, again, "{word}");
        }
        assert!(refused("pay", &answer(r#"{"ok":true,"failed":"press"}"#)).is_none());
    }

    #[test]
    fn a_look_that_was_read_or_an_answer_without_the_time_is_not_unread() {
        for body in [
            r#"{"ok":false}"#,
            r#"{"ok":false,"lookedMs":800}"#,
            r#"{"ok":false,"seen":"nothing","timeRanOut":true}"#,
            r#"{"ok":false,"seen":"not-hittable","timeRanOut":true}"#,
            r#"{"ok":true,"timeRanOut":true}"#,
        ] {
            assert!(not_read("x", &answer(body)).is_none(), "{body}");
        }
        assert!(refused("x", &answer(r#"{"ok":false}"#)).is_none());
    }
}
