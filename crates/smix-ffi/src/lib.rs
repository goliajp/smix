#![doc = include_str!("../README.md")]
#![deny(missing_docs)]

//! smix-ffi — UniFFI v0.32+ FFI scaffolding crate.
//!
//! Wraps the Rust stone API (smix-selector + smix-selector-resolver +
//! smix-screen) into cross-language bindings via UniFFI.
//!
//! Generated bindings (post-build):
//!   - Swift via `uniffi-bindgen-swift` → `bindings/swift/SmixFFI.swift`
//!   - Kotlin via `uniffi-bindgen --language kotlin` → `bindings/kotlin/...`

use smix_selector_resolver::json::{Query, QueryError};

#[allow(
    clippy::large_const_arrays,
    reason = "UniFFI generates a const metadata buffer for the UDL file"
)]
mod scaffolding {
    use super::*;
    uniffi::include_scaffolding!("smix");
}
pub use scaffolding::*;

pub mod driving;

/// The digest of the sources this library was built from, as
/// `smix-ffi-source:<sha256>` (or `smix-ffi-source:unstamped`), NUL-terminated.
///
/// Exported so the bytes survive linking into the shipped `.a` and `.so`;
/// the release checks read them there rather than calling this.
#[unsafe(no_mangle)]
pub extern "C" fn smix_ffi_source_stamp() -> *const std::ffi::c_char {
    concat!(env!("SMIX_FFI_SOURCE_STAMP"), "\0").as_ptr().cast()
}

/// FFI error variants (mirror UDL `[Error]` enum).
#[derive(Debug, thiserror::Error)]
pub enum FfiError {
    /// `tree_json` failed JSON parse to A11yNode.
    #[error("invalid tree JSON: {0}")]
    InvalidTreeJson(String),
    /// `selector_json` failed JSON parse to Selector.
    #[error("invalid selector JSON: {0}")]
    InvalidSelectorJson(String),
}

impl From<QueryError> for FfiError {
    fn from(error: QueryError) -> Self {
        match error {
            QueryError::Tree(cause) => Self::InvalidTreeJson(cause.to_string()),
            QueryError::Selector(cause) => Self::InvalidSelectorJson(cause.to_string()),
        }
    }
}

/// Resolve a selector against an a11y tree, both passed as JSON strings.
///
/// Returns matched node ids (`Vec<String>`) — empty when no match.
///
/// # Errors
/// - [`FfiError::InvalidTreeJson`] when `tree_json` fails to deserialize.
/// - [`FfiError::InvalidSelectorJson`] when `selector_json` fails to deserialize.
pub fn resolve_selector(tree_json: String, selector_json: String) -> Result<Vec<String>, FfiError> {
    Ok(Query::parse(&tree_json, &selector_json)?.identifiers())
}

/// Count selector matches against a tree. Returns total match count
/// (skips index modifier per Playwright "match all" semantics, mirroring
/// `resolve_selector_all` behavior).
///
/// # Errors
/// - [`FfiError::InvalidTreeJson`] when `tree_json` fails to deserialize.
/// - [`FfiError::InvalidSelectorJson`] when `selector_json` fails to deserialize.
pub fn resolve_selector_count(tree_json: String, selector_json: String) -> Result<u32, FfiError> {
    Ok(Query::parse(&tree_json, &selector_json)?.count())
}

/// Resolve selector and return each match's accessibility label.
/// Returns a `Vec<String>` aligned 1:1 with the matched candidate set;
/// empty string when the match's `.label` is None.
///
/// # Errors
/// - [`FfiError::InvalidTreeJson`] when `tree_json` fails to deserialize.
/// - [`FfiError::InvalidSelectorJson`] when `selector_json` fails to deserialize.
pub fn resolve_selector_labels(
    tree_json: String,
    selector_json: String,
) -> Result<Vec<String>, FfiError> {
    Ok(Query::parse(&tree_json, &selector_json)?.labels())
}

/// What `tree_json` did not read of the app, or `None` when it read it: a
/// count of zero on a tree that did not read it says nothing about the
/// screen, and `Locator.toHaveCount(0)` refuses to pass on one.
///
/// # Errors
/// - [`FfiError::InvalidTreeJson`] when `tree_json` fails to deserialize.
pub fn screen_unread(tree_json: String) -> Result<Option<String>, FfiError> {
    Ok(smix_selector_resolver::json::screen_unread(&tree_json)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sanity: empty tree + id selector that doesn't exist → empty Vec.
    /// Mirrors `crates/smix-core-conformance/fixtures/spike-001-empty-tree.json`.
    #[test]
    fn spike_001_empty_tree_id_miss() {
        let tree_json = r#"{"rawType":"other","bounds":{"x":0,"y":0,"w":393,"h":852},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]}"#;
        let selector_json = r#"{"id":"nope"}"#;
        let result = resolve_selector(tree_json.into(), selector_json.into()).unwrap();
        assert!(
            result.is_empty(),
            "expected empty match on empty tree, got {result:?}"
        );
    }

    #[test]
    fn invalid_tree_json_returns_err() {
        let result = resolve_selector("not json".into(), "{}".into());
        assert!(matches!(result, Err(FfiError::InvalidTreeJson(_))));
    }

    #[test]
    fn invalid_selector_json_returns_err() {
        let tree_json = r#"{"rawType":"other","bounds":{"x":0,"y":0,"w":393,"h":852},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]}"#;
        let result = resolve_selector(tree_json.into(), "not json".into());
        assert!(matches!(result, Err(FfiError::InvalidSelectorJson(_))));
    }

    #[test]
    fn resolve_selector_count_returns_zero_on_empty_tree() {
        let tree_json = r#"{"rawType":"other","bounds":{"x":0,"y":0,"w":393,"h":852},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]}"#;
        let selector_json = r#"{"id":"nope"}"#;
        let n = resolve_selector_count(tree_json.into(), selector_json.into()).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn resolve_selector_count_matches_multiple() {
        let tree_json = r#"{"rawType":"other","bounds":{"x":0,"y":0,"w":393,"h":852},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[{"rawType":"button","role":"button","identifier":"a","label":"Item","bounds":{"x":0,"y":0,"w":10,"h":10},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]},{"rawType":"button","role":"button","identifier":"b","label":"Item","bounds":{"x":0,"y":20,"w":10,"h":10},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]}]}"#;
        let selector_json = r#"{"label":"Item"}"#;
        let n = resolve_selector_count(tree_json.into(), selector_json.into()).unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn resolve_selector_labels_returns_each_match_label() {
        let tree_json = r#"{"rawType":"other","bounds":{"x":0,"y":0,"w":393,"h":852},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[{"rawType":"button","role":"button","identifier":"a","label":"First","bounds":{"x":0,"y":0,"w":10,"h":10},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]},{"rawType":"button","role":"button","identifier":"b","label":"Second","bounds":{"x":0,"y":20,"w":10,"h":10},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]}]}"#;
        let selector_json = r#"{"role":"button"}"#;
        let labels = resolve_selector_labels(tree_json.into(), selector_json.into()).unwrap();
        assert_eq!(labels, vec!["First".to_string(), "Second".to_string()]);
    }
}
