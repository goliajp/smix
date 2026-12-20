//! A field that was tapped and then held no keyboard focus.
//!
//! A fill of a field the runner cannot resolve by itself taps the field
//! and then types into whatever holds focus. When nothing does, the
//! runner's answer is about a selector the caller never wrote — "the
//! focused element was not found" — for an element that was found and
//! tapped. What the caller can act on is that the tap landed and focus
//! did not follow, how long the runner looked, and what is on screen.

use crate::field_first::FieldSelection;
use crate::shared_name::NameWithheld;
use crate::*;
use smix_runner_client::RunnerTransportError;
use smix_runner_client::typed_answer::{
    FOCUS_NOT_IN_TARGET, FOCUS_NOT_SEEN, NO_FOCUSED_FIELD, TypedAnswer,
};
use smix_runner_wire::typed::FocusRefusal;

mod named_no_field;
pub(crate) use named_no_field::named_no_field;

/// What the runner saw, when `e` is its not-found answer; an empty
/// string from a runner that says only that it found nothing.
pub(crate) fn runner_saw(e: &RunnerTransportError) -> Option<String> {
    let RunnerTransportError::NonSuccessStatus { status, body, .. } = e else {
        return None;
    };
    if *status != 404 || !body.contains("\"not_found\"") {
        return None;
    }
    let saw = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("saw").and_then(|s| s.as_str()).map(String::from));
    Some(saw.unwrap_or_default())
}

/// What an iOS runner built between releases can answer a target named by
/// its place alone.
const NO_NAME_REFUSED: &str = "tapped names no identifier and no label";

/// The failure that refusal is: such a runner sent nothing, and it cannot
/// judge a field with no name, or whose name was `withheld`. Any other error
/// is given back.
pub(crate) fn older_than_a_place(
    verb: &str,
    selector: &Selector,
    e: RunnerTransportError,
    withheld: Option<NameWithheld>,
) -> Result<ExpectationFailure, RunnerTransportError> {
    let refused = matches!(
        &e,
        RunnerTransportError::NonSuccessStatus { status: 400, body, .. }
            if body.contains(NO_NAME_REFUSED)
    );
    if !refused {
        return Err(e);
    }
    let mut failure = transport_to_failure(e);
    let said = describe_selector(selector);
    let why = match withheld {
        None => format!("{said} has no identifier and no label"),
        Some(_) => {
            format!("smix did not send the name of {said}, because another element carries it too")
        }
    };
    failure.message = format!(
        "{verb}: the runner is older than this smix and cannot judge a field with no name, so \
         nothing was {}: {why}",
        done_by(verb)
    );
    failure.hint = Some(crate::typed::older_runner_hint());
    Ok(failure)
}

/// The failure for `selector`, tapped and holding no focus; `now` is the
/// screen read after the runner gave up, when it could be read.
pub(crate) fn failure(
    selector: &Selector,
    saw: &str,
    now: Option<&A11yNode>,
    done: &str,
) -> ExpectationFailure {
    let mut e = not_taken(selector, saw, now, done);
    e.hint_key_events(LOOK_AT_THE_FIELD, KEY_EVENTS);
    e
}

const LOOK_AT_THE_FIELD: &str = "the tap was delivered and the field did not become the one being \
     typed into while the runner looked. Check in the elements listed here whether something covers \
     the field or it is not editable yet, and run the step again if the screen was still loading.";
/// The option as a caller of the Rust SDK asks for it; the other surfaces
/// name their own.
const KEY_EVENTS: &str = "use `with_force_key_events(true)`";

/// The same failure, with the advice that holds on both platforms only.
fn not_taken(
    selector: &Selector,
    saw: &str,
    now: Option<&A11yNode>,
    done: &str,
) -> ExpectationFailure {
    let saw = if saw.is_empty() {
        "the runner found no element holding focus and no keyboard"
    } else {
        saw
    };
    let init = FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!(
            "{} was tapped and did not take keyboard focus, so nothing was {done}: {saw}",
            describe_selector(selector)
        ),
        selector: Some(selector.clone()),
        hint: Some(LOOK_AT_THE_FIELD.into()),
        // covered, not editable yet, or a focus the tree cannot report: the tap
        // was delivered and nothing read here tells which
        ..FailureInit::caused_by(smix_error::Cause::Unknown)
    };
    with_screen(init, now)
}

/// Turn the refusal into a failure before interpreting any typed read.
/// `withheld` says the request did not carry the name of what was tapped.
pub(crate) async fn check(
    driver: &impl Driver,
    verb: &str,
    field: &FieldSelection<'_>,
    answer: TypedAnswer,
    withheld: Option<NameWithheld>,
) -> Result<TypedAnswer, ExpectationFailure> {
    let refuse = match answer.error.as_deref() {
        Some(FOCUS_NOT_IN_TARGET | FOCUS_NOT_SEEN) => refused,
        _ if answer.no_field_to_clear() => no_field_to_clear,
        _ => return Ok(answer),
    };
    let now = driver.tree(field.include).await.ok();
    let mut e = match withheld {
        Some(who) if answer.error.as_deref() == Some(FOCUS_NOT_IN_TARGET) => {
            name_was_withheld(verb, field.asked, &answer, now.as_ref(), who)
        }
        _ => refuse(verb, field.asked, &answer, now.as_ref()),
    };
    if driver.platform() == Platform::Android {
        // the option does not change whether the focus is checked there
        e.say_key_events_as(None);
    }
    Err(e)
}

/// The runner's words, when `e` is Android's refusal to type for want of a
/// focused field: an answer it gives before any key.
pub(crate) fn no_focused_field(e: &RunnerTransportError) -> Option<&str> {
    match e {
        RunnerTransportError::RefusedNaming { kind, saw, .. } if kind == NO_FOCUSED_FIELD => {
            Some(saw)
        }
        _ => None,
    }
}

/// [`no_focused_field`] for a request that named the field it tapped: that
/// field did not take the focus. A secret's failure shows no screen, which
/// can show the secret in a field that does not mask it.
pub(crate) async fn typing_refused(
    driver: &impl Driver,
    verb: &str,
    field: &FieldSelection<'_>,
    saw: &str,
    secret: bool,
) -> ExpectationFailure {
    let now = if secret {
        None
    } else {
        driver.tree(field.include).await.ok()
    };
    let mut e = failure(field.asked, saw, now.as_ref(), done_by(verb));
    // the option does not change whether the focus is checked on android
    e.say_key_events_as(None);
    e
}

/// Android's `/clear-text` found no focused field that takes text and sent nothing.
pub(crate) fn no_field_to_clear(
    verb: &str,
    asked: &Selector,
    answer: &TypedAnswer,
    now: Option<&A11yNode>,
) -> ExpectationFailure {
    let saw = answer
        .saw
        .as_deref()
        .unwrap_or("no field that takes text held the focus");
    not_taken(asked, saw, now, done_by(verb))
}

fn done_by(verb: &str) -> &'static str {
    if verb == "clear" { "cleared" } else { "typed" }
}

pub(crate) fn refused(
    verb: &str,
    asked: &Selector,
    answer: &TypedAnswer,
    now: Option<&A11yNode>,
) -> ExpectationFailure {
    let mut e = refused_sentence(verb, asked, answer, now);
    e.focus = Some(focus_refusal(answer));
    e
}

fn focus_refusal(answer: &TypedAnswer) -> FocusRefusal {
    FocusRefusal {
        tapped_seen: answer.tapped_seen != Some(false),
        focused: answer.focused.clone(),
        waited_ms: answer.waited_ms,
    }
}

fn refused_sentence(
    verb: &str,
    asked: &Selector,
    answer: &TypedAnswer,
    now: Option<&A11yNode>,
) -> ExpectationFailure {
    let done = done_by(verb);
    if answer.error.as_deref() == Some(FOCUS_NOT_SEEN) {
        return failure(asked, answer.saw.as_deref().unwrap_or_default(), now, done);
    }
    let saw = where_focus_was(answer);
    if answer.focus_arrived.as_deref() == Some(FOCUS_ARRIVED_AFTER_TAP) {
        return reached_no_field(verb, asked, &saw, now);
    }
    if answer.shared_name == Some(true) {
        return name_is_anothers_too(verb, asked, &saw, now);
    }
    let tapped_seen = answer.tapped_seen != Some(false);
    if tapped_seen && answer.tapped_takes_text == Some(true) {
        return failure(asked, &saw, now, done);
    }
    let said = describe_selector(asked);
    let (why, hint, cause) = if tapped_seen {
        (
            format!("did not put the keyboard focus inside what it matched: {saw}"),
            "name the field itself (role: textField with the same words, or its id)",
            FailureCode::ElementNotFound.usual_cause(),
        )
    } else {
        (
            format!(
                "did not put the keyboard focus in it: what was tapped is not in the runner's view of the screen, and {saw}"
            ),
            "what was tapped went away after the tap, or the runner cannot see it: look in the elements listed here for the field that is on the screen now, and name that one",
            // nothing read here tells which of the two it is
            smix_error::Cause::Unknown,
        )
    };
    let init = FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!("{verb}: tapping {said} {why}. Nothing was {done}"),
        selector: Some(asked.clone()),
        hint: Some(hint.into()),
        ..FailureInit::caused_by(cause)
    };
    with_screen(init, now)
}

/// The runner's word for a focus that came after a tap that reached no field.
const FOCUS_ARRIVED_AFTER_TAP: &str = "afterTap";

/// The tap reached no field, and the app put the focus after it in a field
/// that is not where the tap was: a frame or a caption whose tap makes the
/// app focus a field, and that field had moved.
fn reached_no_field(
    verb: &str,
    asked: &Selector,
    saw: &str,
    now: Option<&A11yNode>,
) -> ExpectationFailure {
    let init = FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!(
            "{verb}: tapping {} reached no field; the app then put the keyboard focus in a \
             field that is not where the tap was: {saw}. Nothing was {}",
            describe_selector(asked),
            done_by(verb)
        ),
        selector: Some(asked.clone()),
        hint: Some(
            "name the field itself (its id, or role: textField with the same words), not the \
             frame or caption around it"
                .into(),
        ),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    };
    with_screen(init, now)
}

/// The focus is in no place the tap went to, and more than one element
/// carries the name, so the name does not say which of them was meant.
fn name_is_anothers_too(
    verb: &str,
    asked: &Selector,
    saw: &str,
    now: Option<&A11yNode>,
) -> ExpectationFailure {
    let init = FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!(
            "{verb}: tapping {} did not put the keyboard focus in it: {saw}, and that name does \
             not identify a single target. Nothing was {}",
            describe_selector(asked),
            done_by(verb)
        ),
        selector: Some(asked.clone()),
        hint: Some("give each field its own identifier".into()),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    };
    with_screen(init, now)
}

/// The focus did not go where the tap went, and the request said nothing but
/// that place: what matched is no field, and its name is another element's.
fn name_was_withheld(
    verb: &str,
    asked: &Selector,
    answer: &TypedAnswer,
    now: Option<&A11yNode>,
    who: NameWithheld,
) -> ExpectationFailure {
    let hint = match who {
        NameWithheld::FieldHasIt => {
            "a field carries the same name: to fill that one, name it as a field (its id, or \
             role: textField with the same words); to fill another, give it an identifier of its \
             own and name that"
        }
        NameWithheld::NoFieldHasIt => "name the field itself: give it an identifier of its own",
    };
    let init = FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!(
            "{verb}: tapping {} did not put the keyboard focus where it was tapped: {}. smix does \
             not read what matched as a field, and another element carries its name too. Nothing \
             was {}",
            describe_selector(asked),
            where_focus_was(answer),
            done_by(verb)
        ),
        selector: Some(asked.clone()),
        hint: Some(hint.into()),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    };
    let mut e = with_screen(init, now);
    e.focus = Some(focus_refusal(answer));
    e
}

fn where_focus_was(answer: &TypedAnswer) -> String {
    focus_description(answer)
        .unwrap_or_else(|| "the runner did not say where the keyboard focus was".into())
}

fn focus_description(answer: &TypedAnswer) -> Option<String> {
    let focused = answer.focused.as_ref()?;
    let kind = focused.r#type.as_deref()?;
    let identifier = focused.identifier.as_deref()?;
    let [x, y, w, h] = focused.frame?;
    let waited = Duration::from_millis(answer.waited_ms?).as_secs_f64();
    Some(format!(
        "the keyboard focus is in {kind} \"{identifier}\" at ({x}, {y}, {w}, {h}) after {waited:.1} s"
    ))
}

fn with_screen(init: FailureInit, now: Option<&A11yNode>) -> ExpectationFailure {
    ExpectationFailure::new(match now {
        Some(tree) => init.with_screen(screen_facts(tree, 10)),
        None => init,
    })
}
