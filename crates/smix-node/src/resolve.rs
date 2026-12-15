//! Resolving a selector against a tree, without a runner.

use napi_derive::napi;
use smix_selector_resolver::json::{Query, QueryError};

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
