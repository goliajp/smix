//! A field that was tapped and then held no keyboard focus.
//!
//! A fill of a field the runner cannot resolve by itself taps the field
//! and then types into whatever holds focus. When nothing does, the
//! runner's answer is about a selector the caller never wrote — "the
//! focused element was not found" — for an element that was found and
//! tapped. What the caller can act on is that the tap landed and focus
//! did not follow, how long the runner looked, and what is on screen.

use crate::*;
use smix_runner_client::RunnerTransportError;

/// What the runner saw, when `e` is its not-found answer; an empty
/// string from a runner that says only that it found nothing.
pub(super) fn runner_saw(e: &RunnerTransportError) -> Option<String> {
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
pub(super) fn failure(
    selector: &Selector,
    saw: &str,
    now: Option<&A11yNode>,
) -> ExpectationFailure {
    let saw = if saw.is_empty() {
        "the runner found no element holding focus and no keyboard"
    } else {
        saw
    };
    let init = FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!(
            "{} was tapped and did not take keyboard focus, so nothing was typed: {saw}",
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
    ExpectationFailure::new(match now {
        Some(tree) => init.with_screen(screen_facts(tree, 10)),
        None => init,
    })
}
