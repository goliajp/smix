//! The identifier a language SDK taps and fills by, asked before the tap.

use smix_error::{Cause, FailureCode};
use smix_runner_wire::typed::Tapped;
use smix_selector_resolver::json::{Query, QueryError};

use super::BindingFailure;
use crate::focus_not_taken::named_no_field;
use crate::shared_name::Count;

fn unread(error: QueryError) -> BindingFailure {
    BindingFailure {
        message: error.to_string(),
        code: FailureCode::DriverError,
        cause: Cause::Smix,
        hint: None,
    }
}

/// The identifier a fill of `selector_json` on the screen `tree_json` goes
/// by: the first match's, the one `resolve_selector` gives first, empty when
/// that match has none. `None` when nothing matches.
///
/// Fails when no match with that identifier is or holds a text field and
/// another element carries it too: the runner could tap and type into that
/// one. Not when two or more text fields go by it: the runner refuses that
/// fill itself. With `secret` the failure shows no label, text or value of the
/// screen.
pub fn fill_identifier(
    tree_json: &str,
    selector_json: &str,
    secret: bool,
) -> Result<Option<String>, BindingFailure> {
    let query = Query::parse(tree_json, selector_json).map_err(unread)?;
    let matches = query.matches();
    let Some(first) = matches.first() else {
        return Ok(None);
    };
    let identifier = first.identifier.clone().unwrap_or_default();
    let name = Tapped::of(&identifier, "", None);
    let names_no_field = matches
        .iter()
        .filter(|m| m.identifier.as_deref().unwrap_or_default() == identifier)
        .all(|m| {
            Count::of(query.tree(), m, name.as_ref())
                .names_no_field()
                .is_some()
        });
    if names_no_field {
        let e = named_no_field(query.selector(), first, &identifier, secret, query.tree());
        return Err(e.into());
    }
    Ok(Some(identifier))
}

#[cfg(test)]
#[path = "named_tests.rs"]
mod tests;
