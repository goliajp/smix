//! What a runner's answer to typing into a field becomes: the one place
//! a fill's reading is judged, on both platforms and the binding.

use smix_runner_client::RunnerTransportError;
use smix_runner_client::typed_answer::{LEFT_OUT, TypedAnswer};
use smix_runner_wire::typed::{
    ClearRead, Cleared, Held, IdentifiedBy, TappedSaid, TypedAsk, TypedFacts, TypedRead,
    focus_judged_of,
};
use smix_selector::{Selector, describe_selector};
use smix_selector_resolver::failure::ExpectationFailure;

#[path = "typed_failure.rs"]
mod failure;
use failure::{differs_failure, unread_failure};

const TEXT_DID_NOT_LAND: &str = "text_did_not_land";
const FIELD_NOT_EMPTY: &str = "field_not_empty";
pub(crate) const FOCUS_MOVED: &str = "focus_moved";
const STILL_CHANGING: &str = "still_changing";
const OLDER_RUNNER_HINT: &str =
    "the runner on this port is older than this smix: bring it up again with smix runner up";

/// What a reading is, before the focus note is applied to it.
enum Judged {
    Stands(TypedRead),
    Differs(TypedRead),
    Stopped(TypedRead),
    NotEmpty(TypedRead),
    Refused(RunnerTransportError, Option<&'static str>),
}

/// What `answer` means for a fill: a reading that stands, or the failure
/// it is. `route` is the one that answered; `tapped` is what the driver
/// did about the element it tapped.
pub(crate) fn read_of(
    verb: &str,
    route: &str,
    selector: Option<&Selector>,
    answer: TypedAnswer,
    ask: &TypedAsk,
    tapped: TappedSaid,
) -> Result<TypedRead, ExpectationFailure> {
    let (note, judged_word) = focus_judged_of(tapped, answer.focus_judged.as_deref());
    let said = selector.map(describe_selector).unwrap_or_default();
    let noted = |typed: TypedRead| {
        let typed = match note {
            Some(why) => typed.with_focus_not_judged(why, &said),
            None => typed,
        };
        match judged_word {
            Some(word) => typed.with_focus_judged(word),
            None => typed,
        }
    };
    match judge(route, answer, ask) {
        Judged::Stands(typed) => Ok(noted(typed)),
        Judged::Differs(typed) => Err(differs_failure(verb, selector, noted(typed), ask)),
        Judged::Stopped(typed) => {
            let typed = noted(typed);
            let message = format!(
                "{verb}: typing stopped before all the text was sent: {}",
                typed.why().unwrap_or_default()
            );
            Err(unread_failure(verb, selector, typed, message))
        }
        Judged::NotEmpty(typed) => {
            let typed = noted(typed);
            let message = typed.sentence(verb);
            Err(unread_failure(verb, selector, typed, message))
        }
        Judged::Refused(e, hint) => {
            let mut failure = crate::transport_to_failure(e);
            if let Some(hint) = hint {
                failure.hint = Some(hint.to_string());
            }
            Err(failure)
        }
    }
}

/// What `answer` means for a clear: what the field held before and
/// whether it was read empty after. A field read holding text, or left
/// full, fails as a fill's clear does; only an empty reading is `Matched`.
pub(crate) fn cleared_of(
    verb: &str,
    route: &str,
    selector: Option<&Selector>,
    answer: TypedAnswer,
    ask: &TypedAsk,
    tapped: TappedSaid,
) -> Result<Cleared, ExpectationFailure> {
    let empty = answer.held_length == Some(0) || answer.held == Some(0);
    let left = answer.held_length.filter(|n| *n > 0).or_else(|| {
        answer
            .held
            .filter(|n| *n > 0)
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
    });
    // a field counted as still holding text fails before any other word is
    // read: a runner before `error` says it with `held` alone
    let not_empty = left.is_some();
    if not_empty && answer.error.is_none() {
        let h = hidden(&answer, ask);
        let remains = left.map(|n| Held::shown(n, h.0, kept(answer.held_text.clone(), h)));
        let typed = TypedRead::not_empty(facts(&answer, ask), remains, answer.clears.unwrap_or(1));
        let message = typed.sentence(verb);
        return Err(unread_failure(verb, selector, typed, message));
    }
    // a runner before `ok` said the same with `status`
    let cleared = answer.ok.unwrap_or(answer.status.as_deref() == Some("ok"));
    if !cleared || answer.error.is_some() {
        let typed = read_of(verb, route, selector, answer, ask, tapped)?;
        return Ok(Cleared {
            before: None,
            focus_judged: typed.focus_judged(),
            after: ClearRead::Unread {
                reason: "no_reading".to_string(),
                why: typed.why().unwrap_or_default().to_string(),
            },
            warning: None,
        });
    }
    let h = hidden(&answer, ask);
    let before = answer.before_length.map(|n| Held::shown(n, h.0, None));
    let focus_judged = focus_judged_of(tapped, answer.focus_judged.as_deref()).1;
    let after = if empty {
        ClearRead::Matched
    } else {
        let reason = answer
            .unread_because
            .clone()
            .unwrap_or_else(|| "no_reading".to_string());
        let why = match answer.unread_because.as_deref() {
            Some(w) => reason_of(w, &answer),
            None => "the runner said nothing of what the field held after the clear".to_string(),
        };
        ClearRead::Unread { reason, why }
    };
    Ok(Cleared {
        before,
        focus_judged,
        after,
        warning: None,
    })
}

fn judge(route: &str, answer: TypedAnswer, ask: &TypedAsk) -> Judged {
    let error = answer.error.clone();
    let outcome = answer.read_outcome.clone();
    match (error.as_deref(), outcome.as_deref()) {
        (Some(TEXT_DID_NOT_LAND), Some("differs")) => {
            Judged::Differs(TypedRead::differs(facts(&answer, ask)))
        }
        (Some(TEXT_DID_NOT_LAND), Some("unread")) => Judged::Stopped(unread_of(&answer, ask)),
        (Some(FIELD_NOT_EMPTY), _) => {
            let masked = hidden(&answer, ask);
            let remains = answer
                .remains_length
                .map(|n| Held::shown(n, masked.0, kept(answer.remains_text.clone(), masked)));
            let typed =
                TypedRead::not_empty(facts(&answer, ask), remains, answer.clears.unwrap_or(0));
            Judged::NotEmpty(typed)
        }
        (None, Some("matched")) if answer.ok == Some(true) => {
            Judged::Stands(TypedRead::matched(facts(&answer, ask)))
        }
        (None, Some("unread")) if answer.ok == Some(true) => {
            Judged::Stands(unread_of(&answer, ask))
        }
        // a runner that predates the read says nothing of the field, with
        // `ok:true` or, on iOS, with no `ok` at all
        (None, None) if answer.ok != Some(false) => Judged::Stands(TypedRead::older_runner()),
        (None, None) if answer.ok == Some(false) => Judged::Refused(
            RunnerTransportError::refused(route),
            Some(OLDER_RUNNER_HINT),
        ),
        // the focus refusal (`focus_not_in_target`) is mapped by the drivers
        // before this, with the screen; given here it is still never a
        // reading that stands
        _ => Judged::Refused(refusal(route, &answer, ask), None),
    }
}

fn refusal(route: &str, answer: &TypedAnswer, ask: &TypedAsk) -> RunnerTransportError {
    match answer.error.clone().or_else(|| answer.status.clone()) {
        Some(kind) => RunnerTransportError::RefusedNaming {
            endpoint: route.to_string(),
            saw: match &answer.saw {
                Some(_) if ask.secret => LEFT_OUT.to_string(),
                Some(saw) => saw.clone(),
                None => "no detail given".to_string(),
            },
            kind,
        },
        None => RunnerTransportError::refused(route),
    }
}

/// Whether the field masks, and whether its text may be said at all.
fn hidden(answer: &TypedAnswer, ask: &TypedAsk) -> (bool, bool) {
    let masked = answer.masked == Some(true);
    (masked, masked || ask.secret)
}

/// A runner that ignores `secret` must not leak through the host.
fn kept(text: Option<String>, (_, hidden): (bool, bool)) -> Option<String> {
    if hidden { None } else { text }
}

fn facts(answer: &TypedAnswer, ask: &TypedAsk) -> TypedFacts {
    let h = hidden(answer, ask);
    TypedFacts {
        before: answer.before_length.map(|n| Held::shown(n, h.0, None)),
        after: answer
            .held_length
            .map(|n| Held::shown(n, h.0, kept(answer.held_text.clone(), h))),
        typed_chars: match &ask.reads {
            Some(reads) => reads.chars().count(),
            None => answer.typed_length.unwrap_or(0),
        },
        with_reads: ask.reads.is_some(),
        secret: ask.secret,
        identified_by: answer
            .identified_by
            .as_deref()
            .and_then(IdentifiedBy::of_wire),
    }
}

fn unread_of(answer: &TypedAnswer, ask: &TypedAsk) -> TypedRead {
    let because = answer.unread_because.as_deref().unwrap_or("read_failed");
    let h = hidden(answer, ask);
    if because == STILL_CHANGING
        && let Some(n) = answer.previous_length
    {
        let previous = Held::shown(n, h.0, kept(answer.previous_text.clone(), h));
        return TypedRead::still_changing(facts(answer, ask), previous);
    }
    TypedRead::unread_for(facts(answer, ask), because, reason_of(because, answer))
}

fn reason_of(because: &str, answer: &TypedAnswer) -> String {
    match because {
        "no_value" => "the field has no value the runner can read".into(),
        "field_left" => "the field left the screen once the text was sent".into(),
        FOCUS_MOVED => "the focus moved to another element after the keys".into(),
        "same_as_placeholder" => format!(
            "the field reads its placeholder's own text ({} characters): the runner could \
             not tell this value from the placeholder, so what was typed cannot be told from \
             nothing typed. Type text that differs from the placeholder, or read the field \
             yourself afterwards",
            answer.held_length.unwrap_or(0)
        ),
        STILL_CHANGING => "the field still changed when the bound passed".into(),
        _ => "the field could not be read".into(),
    }
}

#[cfg(test)]
#[path = "typed_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "typed_focus_tests.rs"]
mod focus_tests;
