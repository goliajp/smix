//! How long a command looks for its target when its caller does not say.
//!
//! One table for both platforms: a selector the tree resolves is looked for
//! for [`TargetLook::USUAL_MS`], an `ocrText:` one is looked for once. A
//! caller that says how long passes its own bound instead, with the same
//! meaning on either platform. Every other place that waits the usual time
//! for an element reads it from here.

use smix_selector::Selector;
use std::time::Duration;

/// What a command looks for its target in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetLook {
    /// The accessibility tree: an id, text, label, role or any other
    /// selector the tree resolves.
    Tree,
    /// The pixels, read by text recognition.
    Ocr,
}

impl TargetLook {
    /// How long an element is looked for when the caller does not say, in
    /// milliseconds: the [`TargetLook::Tree`] row, as a constant so a
    /// default written at compile time can read it.
    pub const USUAL_MS: u64 = 5000;

    /// Every row of the table.
    pub const ALL: [TargetLook; 2] = [TargetLook::Tree, TargetLook::Ocr];

    /// How long a tap looks for its target when its caller does not say;
    /// zero is one look.
    #[must_use]
    pub fn default_bound(self) -> Duration {
        match self {
            TargetLook::Tree => Duration::from_millis(Self::USUAL_MS),
            TargetLook::Ocr => Duration::ZERO,
        }
    }

    /// How long a tap on an element the tree resolves looks for it when
    /// its caller does not say: the [`TargetLook::Tree`] row.
    #[must_use]
    pub fn usual() -> Duration {
        TargetLook::Tree.default_bound()
    }

    /// Where a tap on `selector` looks for it; `None` for a point, which is
    /// touched where it is and not looked for.
    #[must_use]
    pub fn of(selector: &Selector) -> Option<TargetLook> {
        match selector {
            Selector::OcrText { .. } => Some(TargetLook::Ocr),
            Selector::Point { .. } => None,
            Selector::Text { .. }
            | Selector::Id { .. }
            | Selector::Label { .. }
            | Selector::Role { .. }
            | Selector::Focused { .. }
            | Selector::Anchor { .. }
            | Selector::LocalizedText { .. }
            | Selector::AnchorRelative { .. }
            | Selector::Fallback { .. } => Some(TargetLook::Tree),
        }
    }
}
