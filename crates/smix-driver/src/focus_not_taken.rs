//! A field that was tapped and then held no keyboard focus.
//!
//! A fill of a field the runner cannot resolve by itself taps the field
//! and then types into whatever holds focus. When nothing does, the
//! runner's answer is about a selector the caller never wrote — "the
//! focused element was not found" — for an element that was found and
//! tapped. What the caller can act on is that the tap landed and focus
//! did not follow, how long the runner looked, and what is on screen.

use crate::field_first::FieldSelection;
use crate::*;
use smix_runner_client::RunnerTransportError;
use smix_runner_client::typed_answer::{FOCUS_NOT_IN_TARGET, TypedAnswer};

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

/// The failure for `selector`, tapped and holding no focus; `now` is the
/// screen read after the runner gave up, when it could be read.
pub(crate) fn failure(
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
        hint: Some(
            "the tap was delivered and the field did not become the one being typed into \
             while the runner looked. Check in the elements listed here whether something \
             covers the field or it is not editable yet, and run the step again if the \
             screen was still loading. If the accessibility tree cannot report this field's \
             focus (a React Native hidden input is the usual case), pass \
             --force-key-events, which types into whatever holds focus without asking."
                .into(),
        ),
        // covered, not editable yet, or a focus the tree cannot report: the tap
        // was delivered and nothing read here tells which
        ..FailureInit::caused_by(smix_error::Cause::Unknown)
    };
    with_screen(init, now)
}

/// Turn the refusal into a failure before interpreting any typed read.
pub(crate) async fn check(
    driver: &impl Driver,
    verb: &str,
    field: &FieldSelection<'_>,
    answer: TypedAnswer,
) -> Result<TypedAnswer, ExpectationFailure> {
    if answer.error.as_deref() == Some(FOCUS_NOT_IN_TARGET) {
        let now = driver.tree(field.include).await.ok();
        return Err(refused(verb, field.asked, &answer, now.as_ref()));
    }
    Ok(answer)
}

pub(crate) fn refused(
    verb: &str,
    asked: &Selector,
    answer: &TypedAnswer,
    now: Option<&A11yNode>,
) -> ExpectationFailure {
    let done = if verb == "clear" { "cleared" } else { "typed" };
    let saw = focus_description(answer)
        .unwrap_or_else(|| "the runner did not say where the keyboard focus was".into());
    if answer.tapped_takes_text == Some(true) {
        return failure(asked, &saw, now, done);
    }
    let init = FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!(
            "{verb}: tapping {} did not put the keyboard focus inside what it matched: {saw}. Nothing was {done}",
            describe_selector(asked)
        ),
        selector: Some(asked.clone()),
        hint: Some(
            "name the field itself (role: textField with the same words, or its id), or focus it first and type with no selector"
                .into(),
        ),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    };
    with_screen(init, now)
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
