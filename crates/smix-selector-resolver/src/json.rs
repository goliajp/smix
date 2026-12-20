//! Resolve the JSON tree and selector supplied by language bindings.

use crate::{resolve_selector, resolve_selector_all};
use smix_screen::A11yNode;
use smix_selector::Selector;

/// Which input could not be read.
#[derive(Debug, thiserror::Error)]
pub enum QueryError {
    /// The accessibility tree could not be decoded.
    #[error("invalid tree JSON: {0}")]
    Tree(#[source] serde_json::Error),
    /// The selector could not be decoded.
    #[error("invalid selector JSON: {0}")]
    Selector(#[source] serde_json::Error),
}

/// What a tree did not read of the app ([`smix_screen::unread_note`]):
/// `Some` when a count of zero on it says nothing about the screen.
///
/// # Errors
/// [`QueryError::Tree`] when `tree` cannot be decoded.
pub fn screen_unread(tree: &str) -> Result<Option<String>, QueryError> {
    let tree: A11yNode = serde_json::from_str(tree).map_err(QueryError::Tree)?;
    Ok(smix_screen::unread_note(&tree))
}

/// A decoded tree and selector for identifier, count and label queries.
pub struct Query {
    tree: A11yNode,
    selector: Selector,
}

impl Query {
    /// Read the tree first, preserving which input was invalid.
    pub fn parse(tree: &str, selector: &str) -> Result<Self, QueryError> {
        Ok(Self {
            tree: serde_json::from_str(tree).map_err(QueryError::Tree)?,
            selector: serde_json::from_str(selector).map_err(QueryError::Selector)?,
        })
    }

    /// The decoded tree.
    pub fn tree(&self) -> &A11yNode {
        &self.tree
    }

    /// The decoded selector.
    pub fn selector(&self) -> &Selector {
        &self.selector
    }

    /// The one element an indexed query picks, or every match.
    pub fn matches(&self) -> Vec<&A11yNode> {
        if self.selector.has_index_modifier() {
            resolve_selector(&self.tree, &self.selector)
                .into_iter()
                .collect()
        } else {
            resolve_selector_all(&self.tree, &self.selector)
        }
    }

    /// The identifiers of [`Query::matches`], empty for a match that has none.
    pub fn identifiers(&self) -> Vec<String> {
        self.matches()
            .into_iter()
            .map(|node| node.identifier.clone().unwrap_or_default())
            .collect()
    }

    /// Count all matches before applying an index.
    pub fn count(&self) -> u32 {
        u32::try_from(resolve_selector_all(&self.tree, &self.selector).len()).unwrap_or(u32::MAX)
    }

    /// One label per match before applying an index, including unnamed nodes.
    pub fn labels(&self) -> Vec<String> {
        resolve_selector_all(&self.tree, &self.selector)
            .into_iter()
            .map(|node| node.label.clone().unwrap_or_default())
            .collect()
    }
}
