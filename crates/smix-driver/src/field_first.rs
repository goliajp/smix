//! Which element a fill or a clear taps for focus.
//!
//! The words of a field are often the words of the heading above it, and
//! the tap's resolver prefers buttons, links and cells, not fields: a fill
//! of `text: Email` tapped the heading, focus stayed where it was, and the
//! text went into another field. A fill or a clear looks for the matches
//! that take text first, at every look, and for any match only when none
//! of them does.

use smix_runner_client::IncludeScope;
use smix_screen::Role;
use smix_selector::{Modifiers, Selector, describe_selector};
use smix_selector_resolver::failure::ExpectationFailure;

pub(crate) struct FieldSelection<'a> {
    pub(crate) asked: &'a Selector,
    pub(crate) include: Option<IncludeScope>,
    preferred: Option<Selector>,
}

impl<'a> FieldSelection<'a> {
    pub(crate) fn new(asked: &'a Selector, include: Option<IncludeScope>) -> Self {
        Self {
            asked,
            include,
            preferred: field_first(asked),
        }
    }

    pub(crate) fn target(&self) -> &Selector {
        self.preferred.as_ref().unwrap_or(self.asked)
    }

    pub(crate) fn say_failure(&self, e: ExpectationFailure) -> ExpectationFailure {
        match self.preferred.as_ref() {
            Some(preferred) => said_of(e, preferred, self.asked),
            None => e,
        }
    }
}

/// What to tap for a fill or a clear of `asked`: the matches that take
/// text when any does, any match otherwise. `None` when `asked` names no
/// field by its words, or picks one by position, which the caller meant
/// over every match.
fn field_first(asked: &Selector) -> Option<Selector> {
    let mut fallback = Role::text_inputs()
        .map(|role| also(asked, role))
        .collect::<Option<Vec<_>>>()?;
    fallback.push(asked.clone());
    Some(Selector::Fallback { fallback })
}

/// `asked`, matched only by an element of `role`.
fn also(asked: &Selector, role: Role) -> Option<Selector> {
    let with = |m: &Modifiers| -> Option<Modifiers> {
        if m.nth.is_some() || m.first.is_some() || m.last.is_some() {
            return None;
        }
        let mut m = m.clone();
        m.and.push(Selector::Role {
            role,
            name: None,
            modifiers: Modifiers::default(),
        });
        Some(m)
    };
    Some(match asked {
        Selector::Text { text, modifiers } => Selector::Text {
            text: text.clone(),
            modifiers: with(modifiers)?,
        },
        Selector::Id { id, modifiers } => Selector::Id {
            id: id.clone(),
            modifiers: with(modifiers)?,
        },
        Selector::Label { label, modifiers } => Selector::Label {
            label: label.clone(),
            modifiers: with(modifiers)?,
        },
        Selector::Role { .. }
        | Selector::Focused { .. }
        | Selector::Anchor { .. }
        | Selector::LocalizedText { .. }
        | Selector::OcrText { .. }
        | Selector::AnchorRelative { .. }
        | Selector::Point { .. }
        | Selector::Fallback { .. } => return None,
    })
}

/// A failure of the tap on `tapped`, said of the selector the caller wrote.
fn said_of(mut e: ExpectationFailure, tapped: &Selector, asked: &Selector) -> ExpectationFailure {
    if e.selector.as_ref() == Some(tapped) {
        e.selector = Some(asked.clone());
    }
    e.message = e
        .message
        .replace(&describe_selector(tapped), &describe_selector(asked));
    e
}
