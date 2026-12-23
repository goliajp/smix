//! What a runner's answer to clearing a field becomes.

use smix_runner_wire::typed::{ClearRead, Cleared};

use super::*;

/// What `answer` means for a clear: what the field held before and
/// whether it was read empty after. A field read holding text, or left
/// full, fails as a fill's clear does; only an empty reading is `Matched`,
/// and only where the runner judged the focus to be in the target sent.
pub(crate) fn cleared_of(
    verb: &str,
    route: &str,
    selector: Option<&Selector>,
    answer: TypedAnswer,
    ask: &TypedAsk,
    tapped: TappedSaid,
) -> Result<Cleared, ExpectationFailure> {
    let left = answer.held_length.filter(|n| *n > 0).or_else(|| {
        answer
            .held
            .filter(|n| *n > 0)
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
    });
    // a field counted as still holding text fails before any other word is
    // read: a runner before `error` says it with `held` alone
    if left.is_some() && answer.error.is_none() {
        let h = hidden(&answer, ask);
        let remains = left.map(|n| Held::shown(n, h.0, kept(answer.held_text.clone(), h)));
        let typed = TypedRead::not_empty(facts(&answer, ask), remains, answer.clears.unwrap_or(1));
        let message = typed.sentence(verb);
        return Err(unread_failure(verb, selector, typed, message));
    }
    let focus = Focus::of(&answer, selector, tapped).on(route, &answer, ask, AskedBy::Option);
    if let Some(word) = answer.clear_lost_its_field() {
        let why = lost_why(word, &answer, ask);
        let typed = focus.noted(TypedRead::unread_for(facts(&answer, ask), word, why));
        return Ok(cleared_from(&typed));
    }
    // a runner before `ok` said the same with `status`
    let cleared = answer.ok.unwrap_or(answer.status.as_deref() == Some("ok"));
    if !cleared || answer.error.is_some() {
        let typed = read_of(verb, route, selector, answer, ask, tapped)?;
        return Ok(Cleared {
            before: None,
            ..cleared_from(&typed)
        });
    }
    let held = TypedFacts {
        after: None,
        ..facts(&answer, ask)
    };
    let forced = answer.unread_because.as_deref() == Some(FOCUS_NOT_JUDGED);
    if answer.held_length == Some(0) || answer.held == Some(0) || forced {
        return Ok(if focus.unjudged || forced {
            cleared_from(&focus.unread(held))
        } else {
            Cleared {
                before: held.before,
                focus_judged: focus.word,
                after: ClearRead::Matched,
                warning: None,
            }
        });
    }
    let (reason, why) = match answer.unread_because.as_deref() {
        Some(w) => (w, reason_of(w, &answer)),
        None => (
            NO_READING,
            "the runner said nothing of what the field held after the clear".to_string(),
        ),
    };
    let typed = focus.noted(TypedRead::unread_for(held, reason, why));
    Ok(cleared_from(&typed))
}

const NO_READING: &str = "no_reading";

/// A clear whose reading is `typed`: never `Matched`.
fn cleared_from(typed: &TypedRead) -> Cleared {
    Cleared {
        before: typed.before().cloned(),
        focus_judged: typed.focus_judged(),
        after: ClearRead::Unread {
            reason: typed.unread_because().unwrap_or(NO_READING).to_string(),
            why: typed.why().unwrap_or_default().to_string(),
        },
        warning: typed.warning().map(String::from),
    }
}

fn lost_why(word: &str, answer: &TypedAnswer, ask: &TypedAsk) -> String {
    match answer.saw.as_ref().filter(|_| !ask.secret) {
        Some(saw) => saw.clone(),
        None if word == FOCUS_LEFT => {
            "the keyboard focus left the field while it was being cleared".to_string()
        }
        None => "the field could not be read back with the focus in it".to_string(),
    }
}
