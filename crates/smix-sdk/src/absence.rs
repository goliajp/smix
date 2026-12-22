use super::*;

/// Which part of this selector this layer cannot evaluate, if any.
///
/// The tree resolver reads an accessibility tree. Three selector forms
/// describe something it cannot see there: `ocrText` is pixels,
/// `localizedText` is a locale map that has to be picked from first,
/// and `anchorRelative` resolves to a shifted coordinate rather than to
/// a node. Each is dispatched above the resolver by the verbs that
/// support it, and matched by nothing when a verb does not.
///
/// Matching nothing is a fine answer to "is it there" — it becomes a
/// wrong one for "is it absent". `assertNotVisible: { ocrText: 'smix
/// fixture' }` passed against a screen showing those words, measured on
/// emulator-5554 next to two controls: the same string as `text:` was
/// found, and `assertNotVisible` with `text:` correctly failed. Nothing
/// had been checked, and the verb reported success.
///
/// A chain counts. `fallback: [id, ocrText]` whose id misses has not
/// been evaluated to the end, so its silence is not evidence either.
#[must_use]
pub fn unevaluable_form(selector: &Selector) -> Option<&'static str> {
    match selector {
        Selector::OcrText { .. } => Some("ocrText"),
        Selector::LocalizedText { .. } => Some("localizedText"),
        Selector::AnchorRelative { .. } => Some("anchorRelative"),
        Selector::Fallback { fallback } => fallback.iter().find_map(unevaluable_form),
        Selector::Text { .. }
        | Selector::Id { .. }
        | Selector::Label { .. }
        | Selector::Role { .. }
        | Selector::Focused { .. }
        | Selector::Anchor { .. }
        | Selector::Point { .. } => None,
    }
}

/// Refuse to call something absent when part of the question went
/// unasked. See [`unevaluable_form`].
pub(crate) fn absence_must_be_looked_for(
    verb: &str,
    selector: &Selector,
) -> Result<(), ExpectationFailure> {
    let Some(form) = unevaluable_form(selector) else {
        return Ok(());
    };
    Err(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: format!(
            "{verb}: this selector contains `{form}`, which is not read from the \
             accessibility tree, and {verb} has no path that evaluates it. Nothing \
             was checked, so reporting the element absent would be a pass with no \
             evidence behind it. `tapOn`, `extendedWaitUntil` and \
             `scrollUntilVisible` do evaluate it; for an absence check, name the \
             element by `id`, `text`, `label` or `role`."
        ),
        selector: Some(selector.clone()),
        ..FailureInit::caused_by(smix_error::Cause::Flow)
    }))
}

/// Turn "element not found: { focused }" into something a caller can act on.
///
/// `inputText: "..."` targets `_focused_`, and when nothing can receive
/// the text both platforms refuse. The sentence they refuse with names
/// the runner's internal spelling of the selector, which tells the
/// person reading it nothing they can do. Two things they can do exist:
/// name the field, or — for a field the accessibility tree cannot
/// address, a React Native hidden input being the usual one — tap it and
/// pass `--force-key-events`. That flag skips the focus question only on
/// iOS; the Android runner still types only into a focused editable
/// field, so the hint says the two apart.
///
/// Above both drivers on purpose. Android has answered this refusal for
/// releases and iOS reached it in 7.1; writing the sentence into each of
/// them is how the two Android gates' refusals came to disagree, one of
/// them still recommending an environment variable that records nothing.
///
/// Only the not-found code is touched. A transport failure from the same
/// call is a different thing, and hanging focus advice on it would send
/// someone to check their selector while the runner is unreachable.
#[must_use]
pub fn focused_fill_refusal(f: ExpectationFailure) -> ExpectationFailure {
    if f.code != FailureCode::ElementNotFound {
        return f;
    }
    let mut out = f;
    out.advice_beside_key_events = None;
    out.message = format!(
        "{} — nothing has keyboard focus and no keyboard is up, so there \
         is nothing here to type into",
        out.message
    );
    out.hint = Some(focused_fill_hint(Some(PASS_THE_FLAG)));
    out
}

const PASS_THE_FLAG: &str = "pass --force-key-events";

fn focused_fill_hint(option: Option<&str>) -> String {
    let name_it = "Name the field — `inputText: { id: \"...\", text: \"...\" }` — or tap it first.";
    let Some(option) = option else {
        return name_it.to_string();
    };
    format!(
        "{name_it} If the accessibility tree cannot address it (a React \
         Native hidden input is the usual case), tap it and {option}: on iOS \
         the text then goes as key events to whatever holds focus without \
         asking the tree. On Android that changes only how the characters \
         are sent; a focused editable field is still needed, so it does not \
         help where none is focused."
    )
}

/// The hint of [`focused_fill_refusal`] with the option as `option` says it,
/// or left out for `None`.
/// It words Android apart itself, so it is the same on both platforms.
pub(crate) fn name_focused_fill_option(f: &mut ExpectationFailure, option: Option<&str>) {
    if f.hint.as_deref() == Some(focused_fill_hint(Some(PASS_THE_FLAG)).as_str()) {
        f.hint = Some(focused_fill_hint(option));
    }
}
