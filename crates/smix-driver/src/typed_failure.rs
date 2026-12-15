//! The failures a fill's reading becomes.

use smix_error::FailureCode;
use smix_runner_wire::typed::{TypedAsk, TypedRead};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::looked::Unverified;

const DIFFERS_HINT: &str = "a field that rewrites what it is given (capitals, separators, a length \
                            limit) reads other text than was typed: say what it will read with reads; \
                            keys lost on the way show as missing characters";

/// The one place a fill's `differs` becomes a failure.
pub(super) fn differs_failure(
    verb: &str,
    selector: Option<&Selector>,
    typed: TypedRead,
    ask: &TypedAsk,
) -> ExpectationFailure {
    let Some(read) = typed.read_value() else {
        let message = typed.sentence(verb);
        return unread_failure(verb, selector, typed, message);
    };
    let said = Unverified::differs(
        FailureCode::AssertionFailed.usual_cause(),
        read,
        typed.sentence(verb),
    );
    let Some(whose) = said.whose() else {
        let message = typed.sentence(verb);
        return unread_failure(verb, selector, typed, message);
    };
    let suggestion = match (typed.after().and_then(|a| a.text.as_deref()), ask.secret) {
        (Some(text), false) if !typed.after().is_some_and(|a| a.truncated) => {
            vec![format!("reads: \"{text}\"")]
        }
        _ => Vec::new(),
    };
    let mut failure = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::AssertionFailed),
        message: said.why().to_string(),
        selector: selector.cloned(),
        hint: Some(DIFFERS_HINT.to_string()),
        suggestions: suggestion,
        ..FailureInit::caused_by(whose)
    });
    failure.typed = Some(typed);
    failure.typed_verb = Some(verb.to_string());
    failure
}

/// The failures whose reading is `unread`: typing stopped part-way, a
/// field not shown empty after the clear.
pub(super) fn unread_failure(
    verb: &str,
    selector: Option<&Selector>,
    typed: TypedRead,
    message: String,
) -> ExpectationFailure {
    let mut failure = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::AssertionFailed),
        message,
        selector: selector.cloned(),
        ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
    });
    failure.typed = Some(typed);
    failure.typed_verb = Some(verb.to_string());
    failure
}
