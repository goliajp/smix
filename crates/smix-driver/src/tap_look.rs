//! How long a tap looks for its target when its caller does not say.
//!
//! One table for both platforms: a selector the tree resolves is looked for
//! for [`crate::TOTAL_TIMEOUT_MS`], an `ocrText:` one is looked for once. A
//! caller that says how long passes its own bound instead, with the same
//! meaning on either platform.

use smix_selector::Selector;
use std::time::Duration;

/// What a tap looks for its target in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapLook {
    /// The accessibility tree: an id, text, label, role or any other
    /// selector the tree resolves.
    Tree,
    /// The pixels, read by text recognition.
    Ocr,
}

impl TapLook {
    /// Every row of the table.
    pub const ALL: [TapLook; 2] = [TapLook::Tree, TapLook::Ocr];

    /// How long a tap looks for its target when its caller does not say;
    /// zero is one look.
    #[must_use]
    pub fn default_bound(self) -> Duration {
        match self {
            TapLook::Tree => Duration::from_millis(crate::TOTAL_TIMEOUT_MS),
            TapLook::Ocr => Duration::ZERO,
        }
    }

    /// How long a tap on an element the tree resolves looks for it when
    /// its caller does not say: the [`TapLook::Tree`] row.
    #[must_use]
    pub fn usual() -> Duration {
        TapLook::Tree.default_bound()
    }

    /// Where a tap on `selector` looks for it; `None` for a point, which is
    /// touched where it is and not looked for.
    #[must_use]
    pub fn of(selector: &Selector) -> Option<TapLook> {
        match selector {
            Selector::OcrText { .. } => Some(TapLook::Ocr),
            Selector::Point { .. } => None,
            Selector::Text { .. }
            | Selector::Id { .. }
            | Selector::Label { .. }
            | Selector::Role { .. }
            | Selector::Focused { .. }
            | Selector::Anchor { .. }
            | Selector::LocalizedText { .. }
            | Selector::AnchorRelative { .. }
            | Selector::Fallback { .. } => Some(TapLook::Tree),
        }
    }
}
