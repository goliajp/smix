//! Authoring tier subcommands.
//!
//! User-facing surface `smix authoring <action>` for composing
//! yaml against a live sim. Backed by the runner's a11y tree + tap
//! synthesis primitives, exposed via smix-sdk.
//!
//! # Actions
//!
//! - `smix authoring suggest '<partial-selector>'` — given a partial
//!   selector spec (`id: qa-*`, `text: /Sign.*/`), lists candidate
//!   selectors that identify matching elements in the live sim state.
//! - `smix authoring capture-taps` — enters an interactive recorder;
//!   user taps a UI element, smix prints all selector shapes that
//!   identify it.
//! - `smix authoring diff-tree <baseline.json>` — semantic diff of
//!   current sim's a11y tree vs a stored baseline. Reports
//!   missing / renamed / re-parented nodes for visual gate use.

use std::path::PathBuf;
use std::process::ExitCode;

use crate::CliError;
use crate::act;
use smix_screen::A11yNode;

mod suggest;
pub use suggest::*;
mod diff;
pub use diff::*;
mod commands;
pub use commands::*;
mod generate;
pub use generate::{GenFormat, generate_actions_json};

/// Discovered candidate for a selector suggestion.
#[derive(Debug, Clone)]
pub struct SelectorCandidate {
    /// Selector spec ready to paste into yaml (`id: <>`, `text: "<>"`).
    pub spec: String,
    /// Human-readable role or type of the matched element.
    pub role: String,
    /// Bounds x, y, w, h.
    pub bounds: (f64, f64, f64, f64),
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod authoring_live_tree_tests {
    use super::*;

    /// A tree a real device produced, captured once and committed.
    ///
    /// The ledger recorded `authoring suggest` as needing a live runner
    /// to verify. Running it produced an answer nobody had: the bare
    /// spec form the help prints matched nothing, because it searched
    /// only `text` while every readable string on an iOS node lives on
    /// `label`. This capture is what makes that checkable from now on
    /// without a simulator.
    const LIVE_TREE: &str = include_str!("../tests/fixtures/live-tree-preferences-2026-07-22.json");

    fn live_tree() -> A11yNode {
        serde_json::from_str(LIVE_TREE).expect("captured tree deserializes into A11yNode")
    }

    #[test]
    fn authoring_live_tree_deserializes_into_a11y_node() {
        assert!(
            !live_tree().children.is_empty(),
            "a captured Settings tree with no children means the capture is wrong, not the parser"
        );
    }

    /// The wildcard form from the help. Preferences carries no `qa-`
    /// prefix, so the assertion is that the form survives a real tree —
    /// not that it hits.
    #[test]
    fn authoring_live_tree_suggest_id_wildcard_runs() {
        let _ = suggest_selectors(&live_tree(), "id: qa-*").len();
    }

    /// The bare form from the help, against a label the capture
    /// contains. This is the assertion that was failing on a device
    /// before the bare form learned to look at labels; without it the
    /// test above passes vacuously.
    #[test]
    fn authoring_live_tree_suggest_bare_string_finds_label() {
        let hits = suggest_selectors(&live_tree(), "General");
        assert!(
            !hits.is_empty(),
            "the bare spec form found nothing for a label the capture contains — \
             on iOS the readable string is the label, and 0 of 33 nodes here carry `text`"
        );
    }
}

#[cfg(test)]
mod authoring_generate_tests {
    use super::{GenFormat, generate_actions_json};

    const ACTIONS: &str = concat!(
        r#"[{"kind":"tap","selector":{"id":"go"},"timestampMs":1},"#,
        r#"{"kind":"fill","selector":{"id":"q"},"text":"smix","timestampMs":2},"#,
        r#"{"kind":"clear","selector":{"id":"q"},"timestampMs":3}]"#
    );

    #[test]
    fn maestro_carries_the_actions() {
        let y = generate_actions_json(ACTIONS.as_bytes(), GenFormat::Maestro, "com.x", "recorded")
            .expect("maestro");
        assert!(y.contains("tapOn"), "{y}");
        assert!(y.contains("inputText"), "{y}");
    }

    #[test]
    fn rust_is_a_test_fn() {
        let r = generate_actions_json(ACTIONS.as_bytes(), GenFormat::Rust, "com.x", "recorded")
            .expect("rust");
        assert!(r.contains("async fn recorded"), "{r}");
    }

    #[test]
    fn empty_actions_is_an_error_not_a_swallow() {
        assert!(generate_actions_json(b"[]", GenFormat::Maestro, "com.x", "recorded").is_err());
    }

    #[test]
    fn bad_json_errors() {
        assert!(
            generate_actions_json(b"not json", GenFormat::Maestro, "com.x", "recorded").is_err()
        );
    }
}
