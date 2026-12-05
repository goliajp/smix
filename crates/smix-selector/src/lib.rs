#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

//! smix-selector — Selector enum + Modifiers + AnchorBox + `match_text`
//! (stone).
//!
//! # Scope
//!
//! - Pure types (`Selector`, `Pattern`, `Modifiers`, `AnchorBox`,
//!   `IndexModifiers`) with serde wire compatibility (camelCase JSON,
//!   matching SDK / CLI / MCP / runner-client wire shape).
//! - Pure functions (`match_text`, `describe_selector`) — no I/O, no Tree
//!   traversal (the resolver lives in `smix-selector-resolver`).
//!
//! # Selector forms
//!
//! 11 variants. Six are mutually exclusive base forms, whose field
//! presence is the wire discriminator:
//! 1. Text (string / regex)
//! 2. Id (string strict equal vs node.identifier)
//! 3. Label (string strict equal vs node.label)
//! 4. Role { role, name?: pattern } (role enum + optional pattern name)
//! 5. Focused (focused: true — runtime-resolved current focus target)
//! 6. Anchor (anchor-only, no own base; spatial keys do the filtering)
//!
//! The other five are later sense layers, each dispatched directly by
//! the adapter: LocalizedText, OcrText, AnchorRelative, Point, Fallback.
//!
//! # Modifiers / AnchorBox (recursive)
//!
//! Base 1-4 stack `Modifiers` (6 spatial + 3 index). Base 6 (Anchor)
//! stacks only `IndexModifiers` (no nested spatial — anchor IS the
//! spatial intent already). Base 5 (Focused) stacks nothing.
//!
//! # `Pattern` wire form (string-or-regex union, serde-friendly)
//!
//! A native regex object doesn't survive JSON serialization, so a
//! `string | regex` union needs an explicit wire form:
//! - `"plain"` (untagged string) — string strict equal (case-insensitive,
//!   for maestro parity)
//! - `{ "regex": "pattern", "flags": "i" }` (object tag) — regex form,
//!   auto-/i flag inject if absent
//!
//! Runtime compile happens inside `match_text` (no cache at the stone
//! layer; resolver / SDK callers may memoize externally if needed).

#![doc(html_root_url = "https://docs.smix.dev/smix-selector")]

mod pattern;
mod quotes;

pub use pattern::{CompiledPattern, Pattern};

mod model;
mod parse;

pub use model::{AnchorBox, IndexModifiers, Modifiers, Selector, True};
pub use parse::{ROLE_NAMES, match_text, match_text_compiled, point_from_str, role_from_name};
// Re-export `Role` at the crate root so adapter crates
// building `Selector::Role { role, .. }` can `use smix_selector::Role`
// alongside `smix_selector::Selector` without pulling `smix-screen`
// as a direct dependency. Role is fundamentally a wire concept —
// selectors, adapters, and resolvers all touch it — so this belongs
// next to the other wire types here.
pub use smix_screen::Role;

// -------------------- describe_selector ----------------------------------

/// Human / AI-readable rendering of a [`Selector`] for error prompts and
/// logs. Stable enough that AI can pattern-match against past failures.
#[must_use]
pub fn describe_selector(s: &Selector) -> String {
    let mut parts: Vec<String> = Vec::new();
    match s {
        Selector::Anchor { anchor, index } => {
            if let Some(v) = anchor.near.as_deref() {
                parts.push(format!("anchor.near=({})", describe_selector(v)));
            }
            if let Some(v) = anchor.below.as_deref() {
                parts.push(format!("anchor.below=({})", describe_selector(v)));
            }
            if let Some(v) = anchor.above.as_deref() {
                parts.push(format!("anchor.above=({})", describe_selector(v)));
            }
            if let Some(v) = anchor.left_of.as_deref() {
                parts.push(format!("anchor.leftOf=({})", describe_selector(v)));
            }
            if let Some(v) = anchor.right_of.as_deref() {
                parts.push(format!("anchor.rightOf=({})", describe_selector(v)));
            }
            if let Some(v) = anchor.inside.as_deref() {
                parts.push(format!("anchor.inside=({})", describe_selector(v)));
            }
            if let Some(v) = anchor.ancestor.as_deref() {
                parts.push(format!("anchor.ancestor=({})", describe_selector(v)));
            }
            if parts.is_empty() {
                parts.push("anchor.empty".into());
            }
            if let Some(nth) = index.nth {
                parts.push(format!("nth={}", nth));
            }
            if index.first == Some(true) {
                parts.push("first".into());
            }
            if index.last == Some(true) {
                parts.push("last".into());
            }
            return format!("{{ {} }}", parts.join(", "));
        }
        Selector::Focused { .. } => return "{ focused }".into(),
        Selector::Text { text, modifiers } => {
            parts.push(format!("text={}", format_pattern(text)));
            append_modifiers(modifiers, &mut parts);
        }
        Selector::Id { id, modifiers } => {
            parts.push(format!("id=\"{}\"", id));
            append_modifiers(modifiers, &mut parts);
        }
        Selector::Label { label, modifiers } => {
            parts.push(format!("label=\"{}\"", label));
            append_modifiers(modifiers, &mut parts);
        }
        Selector::Role {
            role,
            name,
            modifiers,
        } => {
            match name {
                Some(n) => parts.push(format!(
                    "role={}, name={}",
                    role.as_str(),
                    format_pattern(n)
                )),
                None => parts.push(format!("role={}", role.as_str())),
            }
            append_modifiers(modifiers, &mut parts);
        }
        Selector::LocalizedText {
            localized_text,
            modifiers,
        } => {
            let entries: Vec<String> = localized_text
                .iter()
                .map(|(k, v)| format!("{}=\"{}\"", k, v))
                .collect();
            parts.push(format!("localized_text={{{}}}", entries.join(", ")));
            append_modifiers(modifiers, &mut parts);
        }
        Selector::OcrText {
            ocr_text,
            locales,
            modifiers,
        } => {
            if locales.is_empty() {
                parts.push(format!("ocr_text=\"{}\"", ocr_text));
            } else {
                parts.push(format!(
                    "ocr_text=\"{}\", locales=[{}]",
                    ocr_text,
                    locales.join(", ")
                ));
            }
            append_modifiers(modifiers, &mut parts);
        }
        Selector::AnchorRelative { anchor, dx, dy } => {
            parts.push(format!(
                "anchored.anchor=({}), dx={}, dy={}",
                describe_selector(anchor),
                dx,
                dy
            ));
        }
        Selector::Point { nx, ny } => {
            parts.push(format!("point=({}, {})", nx, ny));
        }
        Selector::Fallback { fallback } => {
            let chain: Vec<String> = fallback.iter().map(describe_selector).collect();
            parts.push(format!("fallback=[{}]", chain.join(", ")));
        }
    }
    format!("{{ {} }}", parts.join(", "))
}

fn append_modifiers(m: &Modifiers, parts: &mut Vec<String>) {
    if let Some(v) = m.near.as_deref() {
        parts.push(format!("near=({})", describe_selector(v)));
    }
    if let Some(v) = m.below.as_deref() {
        parts.push(format!("below=({})", describe_selector(v)));
    }
    if let Some(v) = m.above.as_deref() {
        parts.push(format!("above=({})", describe_selector(v)));
    }
    if let Some(v) = m.left_of.as_deref() {
        parts.push(format!("leftOf=({})", describe_selector(v)));
    }
    if let Some(v) = m.right_of.as_deref() {
        parts.push(format!("rightOf=({})", describe_selector(v)));
    }
    if let Some(v) = m.inside.as_deref() {
        parts.push(format!("inside=({})", describe_selector(v)));
    }
    if let Some(v) = m.ancestor.as_deref() {
        parts.push(format!("ancestor=({})", describe_selector(v)));
    }
    if let Some(nth) = m.nth {
        parts.push(format!("nth={}", nth));
    }
    if m.first == Some(true) {
        parts.push("first".into());
    }
    if m.last == Some(true) {
        parts.push("last".into());
    }
    for (name, v) in [
        ("enabled", m.enabled),
        ("selected", m.selected),
        ("checked", m.checked),
    ] {
        if let Some(v) = v {
            parts.push(format!("{name}={v}"));
        }
    }
}

fn format_pattern(p: &Pattern) -> String {
    match p {
        Pattern::Text(s) => format!("{:?}", s),
        Pattern::Regex { regex, flags } => format!("/{}/{}", regex, flags),
    }
}

#[cfg(test)]
mod modifiers_is_empty_tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        assert!(Modifiers::default().is_empty());
    }

    /// The three call sites this replaced each missed at least `and`,
    /// and reported a conjoined selector as carrying no modifiers —
    /// which made two emitters write it out without its conjunction and
    /// the driver send it to a route that cannot evaluate one.
    #[test]
    fn a_conjunction_is_not_empty() {
        let m = Modifiers {
            and: vec![Selector::Id {
                id: "save".into(),
                modifiers: Modifiers::default(),
            }],
            ..Modifiers::default()
        };
        assert!(!m.is_empty());
    }

    /// The two recorder emitters also predated these two.
    #[test]
    fn inside_and_ancestor_are_not_empty() {
        let sel = || {
            Box::new(Selector::Text {
                text: Pattern::Text("Row".into()),
                modifiers: Modifiers::default(),
            })
        };
        assert!(
            !Modifiers {
                inside: Some(sel()),
                ..Modifiers::default()
            }
            .is_empty()
        );
        assert!(
            !Modifiers {
                ancestor: Some(sel()),
                ..Modifiers::default()
            }
            .is_empty()
        );
    }
}

#[cfg(test)]
mod has_index_modifier_tests {
    use super::*;

    #[test]
    fn plain_text_has_no_index() {
        assert!(
            !Selector::Text {
                text: Pattern::Text("Save".into()),
                modifiers: Modifiers::default(),
            }
            .has_index_modifier()
        );
    }

    #[test]
    fn nth_on_text_is_an_index() {
        assert!(
            Selector::Text {
                text: Pattern::Text("Save".into()),
                modifiers: Modifiers {
                    nth: Some(1),
                    ..Modifiers::default()
                },
            }
            .has_index_modifier()
        );
    }

    /// The variant both hand-written copies stopped short of. The
    /// resolver reads `OcrText`'s index modifiers, so before this the
    /// same selector picked one match through a flow and returned every
    /// match through the node and FFI surfaces.
    #[test]
    fn nth_on_ocr_text_is_an_index() {
        assert!(
            Selector::OcrText {
                ocr_text: "Save".into(),
                locales: Vec::new(),
                modifiers: Modifiers {
                    nth: Some(1),
                    ..Modifiers::default()
                },
            }
            .has_index_modifier()
        );
    }
}
