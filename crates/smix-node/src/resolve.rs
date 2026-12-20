//! Resolving a selector against a tree, without a runner.

use napi::Env;
use napi_derive::napi;
use smix_selector_resolver::json::{Query, QueryError};

use crate::rejection::Rejection;

fn query_err(error: QueryError) -> napi::Error {
    napi::Error::from_reason(error.to_string())
}

/// Resolve a selector against a tree and return the matched identifiers.
/// Index modifiers pick a single result; otherwise every match's id.
#[napi]
pub fn resolve_selector(tree_json: String, selector_json: String) -> napi::Result<Vec<String>> {
    Ok(Query::parse(&tree_json, &selector_json)
        .map_err(query_err)?
        .identifiers())
}

/// What a tree did not read of the app, or `null` when it read it: a count
/// of zero on a tree that did not read it says nothing about the screen.
#[napi]
pub fn screen_unread(tree_json: String) -> napi::Result<Option<String>> {
    smix_selector_resolver::json::screen_unread(&tree_json).map_err(query_err)
}

/// Count selector matches against a tree (ignores index modifiers, matching
/// Playwright "match all" semantics).
#[napi]
pub fn resolve_selector_count(tree_json: String, selector_json: String) -> napi::Result<u32> {
    Ok(Query::parse(&tree_json, &selector_json)
        .map_err(query_err)?
        .count())
}

/// Resolve a selector and return each match's accessibility label (empty
/// string where a match has none), aligned 1:1 with the match set.
#[napi]
pub fn resolve_selector_labels(
    tree_json: String,
    selector_json: String,
) -> napi::Result<Vec<String>> {
    Ok(Query::parse(&tree_json, &selector_json)
        .map_err(query_err)?
        .labels())
}

/// The identifier a fill of a selector on a tree taps and fills by: the first
/// match's, empty when that match has none; `null` when nothing matches.
///
/// Throws, before any request, when no match with that identifier is a text
/// field or holds one and another element carries it too, unless two or more
/// text fields go by it: the runner refuses that fill itself.
/// The `Error` carries `code`, `cause` and `hint`; with `secret` it shows
/// no label, text or value of the screen.
#[napi]
pub fn fill_identifier(
    env: Env,
    tree_json: String,
    selector_json: String,
    secret: bool,
) -> napi::Result<Option<String>> {
    smix_driver::binding::fill_identifier(&tree_json, &selector_json, secret)
        .map_err(|failure| Rejection::from(failure).into_error(&env))
}
