//! What is said of keys iOS sent without a judged focus.

use smix_runner_client::typed_answer::TypedAnswer;
use smix_runner_wire::typed::{FOCUS_NOT_JUDGED, FocusJudged, TypedAsk};

/// Whether an answer to keys sent at a target is iOS's in key-events mode,
/// which goes on where the focus was not judged. Only iOS has `/fill` and
/// `/clear`; both platforms have `/input-text`, and there only iOS gives
/// this reason for an unread field.
pub(super) fn went_on_unjudged(route: &str, answer: &TypedAnswer, ask: &TypedAsk) -> bool {
    let said = answer.error.is_none() && answer.unread_because.as_deref() == Some(FOCUS_NOT_JUDGED);
    ask.key_events && (said || matches!(route, "/fill" | "/clear"))
}

/// How the caller asked for key-events mode, as `why` says it.
#[derive(Clone, Copy)]
pub(super) enum AskedBy {
    /// The command line, a flow and the MCP tool.
    Option,
    /// A language binding, which has no option of that name.
    Binding,
}

/// Why a reading of iOS's key-events mode is unread: the keys went out
/// without the focus seen in the field, after 4 delete keys at most, and
/// after none on `/input-text`, which never clears.
pub(super) fn forced_why(
    route: &str,
    said: &str,
    answer: &TypedAnswer,
    asked_by: AskedBy,
) -> String {
    let word = answer
        .focus_judged
        .as_deref()
        .and_then(FocusJudged::of_wire);
    let elsewhere = answer
        .focused
        .as_ref()
        .filter(|_| word == Some(FocusJudged::Elsewhere))
        .and_then(|f| Some((f.r#type.as_deref()?, f.identifier.as_deref()?)))
        .map(|(kind, identifier)| format!("; it was in {kind} \"{identifier}\""))
        .unwrap_or_default();
    let left = match route {
        "/input-text" => "no clear was requested and the resulting text was not read",
        _ => "old text may remain in the field",
    };
    // on ios only a binding sends `/input-text`
    let how = match (asked_by, route) {
        (AskedBy::Binding, _) | (AskedBy::Option, "/input-text") => "in key-events mode",
        (AskedBy::Option, _) => "with --force-key-events or `forceKeyEvents`",
    };
    format!("typed {how}: the keyboard focus was not seen in {said}{elsewhere}; {left}")
}
