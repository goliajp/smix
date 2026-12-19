//! The refusal of a fill that names its field by an identifier that says
//! nothing of it.

use super::*;
use smix_selector_resolver::tappable_kind;

/// One for every selector and SDK: an `id` alone can match the caption first,
/// and no selector moves the tap off the first element with the identifier.
const HINT: &str = "give the text field an identifier that no other element carries, and fill by \
                    that identifier";

/// What `asked` matched, `matched` first, is not a field, and `identifier`,
/// all the binding has to name it by, is another element's too. A `secret`'s
/// refusal shows the identifier and nothing else of the selector or the screen.
pub(crate) fn named_no_field(
    asked: &Selector,
    matched: &A11yNode,
    identifier: &str,
    secret: bool,
    tree: &A11yNode,
) -> ExpectationFailure {
    let said = if secret {
        "the selector".to_string()
    } else {
        describe_selector(asked)
    };
    let why = match tappable_kind(matched) {
        Some(kind) => format!(
            "matched a {kind}, and another element carries the {kind}'s identifier \"{identifier}\" \
             too. This SDK taps and names a field by its identifier alone, so the tap could go to \
             the {kind} and the text to another field"
        ),
        None => format!(
            "matched an element smix does not read as a text field, and another element carries \
             its identifier \"{identifier}\" too. This SDK taps and names a field by its \
             identifier alone, so the text could go to another field"
        ),
    };
    let init = FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!("fill: {said} {why}. Nothing was tapped or typed"),
        selector: (!secret).then(|| asked.clone()),
        hint: Some(HINT.into()),
        ..FailureInit::caused_by(smix_error::Cause::Flow)
    };
    with_screen(init, (!secret).then_some(tree))
}
