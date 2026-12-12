use crate::{Pattern, Role};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

// -------------------- Selector enum --------------------------------------

/// Modifier set stackable on Text / Id / Label / Role base forms.
/// Spatial keys (near/below/above/leftOf/rightOf/inside) carry recursive
/// selectors that resolve to an anchor node; index keys (nth/first/last)
/// pick from the surviving candidate list.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Modifiers {
    /// Anchor sub-selector — candidate must be geometrically near it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub near: Option<Box<Selector>>,
    /// Anchor sub-selector — candidate must be below it (larger y center).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub below: Option<Box<Selector>>,
    /// Anchor sub-selector — candidate must be above it (smaller y center).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub above: Option<Box<Selector>>,
    /// Anchor sub-selector — candidate must be to its left.
    #[serde(rename = "leftOf", skip_serializing_if = "Option::is_none")]
    pub left_of: Option<Box<Selector>>,
    /// Anchor sub-selector — candidate must be to its right.
    #[serde(rename = "rightOf", skip_serializing_if = "Option::is_none")]
    pub right_of: Option<Box<Selector>>,
    /// Anchor sub-selector — candidate must be geometrically inside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside: Option<Box<Selector>>,
    /// Ancestor sub-selector — candidate's a11y tree parent chain
    /// (recursive ancestors, excluding self) must contain at least one
    /// node matching this sub-selector. Different from
    /// [`Modifiers::inside`] (geometric bounds-containment): `ancestor`
    /// walks the a11y tree parent chain — structural filter, not spatial.
    /// Use this to disambiguate same-label candidates living under
    /// different ancestor subtrees (e.g. a bottom tab and a sub-tab both
    /// labeled `"Tracking"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ancestor: Option<Box<Selector>>,
    /// Pick the nth match (0-indexed) from the surviving candidates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nth: Option<usize>,
    /// Pick the first match (`true`) — overridden by `nth` if both set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<bool>,
    /// Pick the last match (`true`) — overridden by `nth` if both set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<bool>,
    /// Sub-selectors the candidate **itself** must also match.
    ///
    /// This is the conjunction: `{ id: X, text: Y }` is `Id { id: X }`
    /// with `Y` here, and means the one element that is both. Distinct
    /// from the spatial keys, which constrain a candidate by *another*
    /// node's geometry, and from `ancestor`, which constrains it by its
    /// parent chain — those ask about neighbours, this asks about the
    /// candidate.
    ///
    /// It exists because the two lines were already being written.
    /// Maestro's selectors are conjunctions, six blocks in the guides
    /// are written as one, and the parser resolved them by testing keys
    /// in whichever order each call site used — `id` first in the tap
    /// path, `text` first in `visible_to_selector` — so the same map
    /// meant different things at different verbs, silently.
    ///
    /// Empty for every selector that names one thing, which is almost
    /// all of them; it serializes away entirely in that case, so the
    /// wire and the SDKs are unchanged by its arrival.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub and: Vec<Selector>,
    /// The candidate takes input (`true`) or is disabled (`false`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// The candidate is (or is not) the selected one of its group: a
    /// tab, a segment, a picked list row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
    /// The candidate is (or is not) checked: a switch, checkbox or radio
    /// that is on. Anything that cannot be checked reads as not checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
}

impl Modifiers {
    /// Whether nothing is stacked on the base selector.
    ///
    /// Three crates each answered this with their own list of fields to
    /// check, and all three drifted: every one of them predated `and`
    /// and so reported a conjoined selector as unmodified, and two also
    /// predated `inside` and `ancestor`. What that costs depends on the
    /// caller — the emitters write the short selector form and drop the
    /// modifiers on the floor; the driver's dispatch sends the selector
    /// to a runner route that evaluates the base and ignores the rest.
    /// Both report success.
    ///
    /// Derived from `PartialEq` against the default rather than
    /// enumerated, so a modifier added later is covered on arrival
    /// instead of when someone remembers three call sites.
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

impl Selector {
    /// The modifier set this form carries, when it carries one.
    ///
    /// `Point` and `Fallback` do not: a coordinate has nothing to
    /// narrow, and a fallback chain's elements carry their own.
    ///
    /// Written because reading `and` needed the modifiers of an
    /// arbitrary selector and every existing reader had its own match
    /// over the enum — a shape where a form added later is silently
    /// skipped by whichever reader nobody updated.
    #[must_use]
    pub fn modifiers(&self) -> Option<&Modifiers> {
        match self {
            Selector::Text { modifiers, .. }
            | Selector::Id { modifiers, .. }
            | Selector::Label { modifiers, .. }
            | Selector::Role { modifiers, .. }
            | Selector::LocalizedText { modifiers, .. }
            | Selector::OcrText { modifiers, .. } => Some(modifiers),
            // `Anchor` stacks only index modifiers, `Focused` stacks
            // nothing, and `Point` / `Fallback` / `AnchorRelative` have
            // no `Modifiers` field at all. Listed rather than caught by
            // a wildcard so a form added later has to be decided about.
            Selector::Anchor { .. }
            | Selector::Focused { .. }
            | Selector::AnchorRelative { .. }
            | Selector::Point { .. }
            | Selector::Fallback { .. } => None,
        }
    }

    /// Whether an index modifier (`nth` / `first` / `last`) picks one
    /// match out of many, rather than every match being wanted.
    ///
    /// Two crates each kept a copy of this, both listing the base forms
    /// by hand, and both stopped at `LocalizedText` — so `OcrText` with
    /// an `nth` fell into a `_ => false` arm and was reported as
    /// carrying no index at all. The resolver honours it, so the answer
    /// depended on which surface asked: a flow got its indexed pick and
    /// the node and FFI surfaces got every match.
    ///
    /// `Anchor` keeps its own index shape (spatial keys without the
    /// rest of `Modifiers`), so it is named here rather than reached
    /// through [`Self::modifiers`].
    pub fn has_index_modifier(&self) -> bool {
        if let Selector::Anchor { index, .. } = self {
            return index.nth.is_some() || index.first.is_some() || index.last.is_some();
        }
        self.modifiers()
            .is_some_and(|m| m.nth.is_some() || m.first.is_some() || m.last.is_some())
    }
}

/// Anchor base form's spatial keys. Identical shape to the spatial half
/// of [`Modifiers`] but without nth/first/last (Anchor stacks
/// IndexModifiers separately).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct AnchorBox {
    /// Anchor sub-selector — see [`Modifiers::near`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub near: Option<Box<Selector>>,
    /// Anchor sub-selector — see [`Modifiers::below`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub below: Option<Box<Selector>>,
    /// Anchor sub-selector — see [`Modifiers::above`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub above: Option<Box<Selector>>,
    /// Anchor sub-selector — see [`Modifiers::left_of`].
    #[serde(rename = "leftOf", skip_serializing_if = "Option::is_none")]
    pub left_of: Option<Box<Selector>>,
    /// Anchor sub-selector — see [`Modifiers::right_of`].
    #[serde(rename = "rightOf", skip_serializing_if = "Option::is_none")]
    pub right_of: Option<Box<Selector>>,
    /// Anchor sub-selector — see [`Modifiers::inside`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside: Option<Box<Selector>>,
    /// Anchor sub-selector — see [`Modifiers::ancestor`]. The top-level
    /// `Modifiers` has carried this since the resolver learned structural
    /// containment; the anchor form did not, so all three SDKs (which do
    /// expose it on their AnchorBox) had it silently dropped by serde and
    /// got a wider candidate set than they asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ancestor: Option<Box<Selector>>,
}

/// IndexModifiers — the subset BaseAnchor can stack. Kept separate from
/// [`Modifiers`] so anchor callers can't accidentally write the top-level
/// spatial form (which would be two surfaces for the same intent).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexModifiers {
    /// Pick the nth match (0-indexed) from the surviving candidates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nth: Option<usize>,
    /// Pick the first match (`true`) — overridden by `nth` if both set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<bool>,
    /// Pick the last match (`true`) — overridden by `nth` if both set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<bool>,
}

/// Selector — 11 variants: 6 base forms (Text / Id / Label / Role /
/// Focused / Anchor), whose field presence is the wire discriminator,
/// plus 5 later layers (LocalizedText / OcrText / AnchorRelative /
/// Point / Fallback).
///
/// Each variant carries its base-shape fields *and* the modifier set
/// stackable on that base. `serde(untagged)` keeps the JSON wire form
/// free of any explicit tag: there is no `{type: "text", ...}`
/// discriminator — the *presence* of the `text` / `id` / `label` /
/// `role` / `focused` / `anchor` field is itself the discriminator.
/// The wire shape matches the SDK / CLI / MCP / runner-client 1:1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Selector {
    /// `{ text: 'hello' | /^hi/, ...modifiers }`
    Text {
        /// Text pattern (literal or regex).
        text: Pattern,
        /// Stacked spatial + index modifiers.
        #[serde(flatten)]
        modifiers: Modifiers,
    },
    /// `{ id: 'btn-xyz', ...modifiers }`
    Id {
        /// Accessibility identifier (strict equal).
        id: String,
        /// Stacked spatial + index modifiers.
        #[serde(flatten)]
        modifiers: Modifiers,
    },
    /// `{ label: 'Settings', ...modifiers }`
    Label {
        /// Accessibility label (strict equal).
        label: String,
        /// Stacked spatial + index modifiers.
        #[serde(flatten)]
        modifiers: Modifiers,
    },
    /// `{ role: 'button', name?: pattern, ...modifiers }`
    Role {
        /// Semantic role.
        role: Role,
        /// Optional accessible-name pattern (label / title / text scan).
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<Pattern>,
        /// Stacked spatial + index modifiers.
        #[serde(flatten)]
        modifiers: Modifiers,
    },
    /// `{ focused: true }` — no modifiers (focus is runtime-resolved).
    Focused {
        /// Always `true` on the wire. Deserialized as a discriminator.
        focused: True,
    },
    /// `{ anchor: { ...spatial keys }, ...indexModifiers }`
    Anchor {
        /// Spatial-only anchor sub-selectors (AnchorBox has no nth/first/last).
        anchor: AnchorBox,
        /// Index pick applied after spatial filtering.
        #[serde(flatten)]
        index: IndexModifiers,
    },
    /// `{ localized_text: { en: "Submit", ja: "送信", es: "Enviar" }, ...modifiers }`
    /// — sense layer L4. Per-locale text table for
    /// elements whose visible text varies across locales when no stable
    /// accessibilityIdentifier is exposed. Adapter desugars this variant to
    /// `Selector::Text { text: <picked-by-current-locale> }` before passing
    /// to the resolver — the resolver itself never sees `LocalizedText`
    /// (unreachable arm in resolver match). Locale is read from the last
    /// `launchApp -AppleLanguages` argument the adapter parsed; fallback to
    /// "en" when current locale not in table (or no launchApp seen yet).
    LocalizedText {
        /// Locale code → text mapping. Locale codes are bare BCP-47 language
        /// subtag (e.g. "en", "ja", "es"), matching the `(xx)` form
        /// inside `-AppleLanguages "(xx)"`. BTreeMap for stable iteration
        /// + deterministic debug / test output.
        #[serde(rename = "localizedText", alias = "localized_text")]
        localized_text: BTreeMap<String, String>,
        /// Stacked spatial + index modifiers.
        #[serde(flatten)]
        modifiers: Modifiers,
    },
    /// `{ ocr_text: "Submit", locales: ["en"], ...modifiers }` — sense
    /// layer L5. Apple Vision OCR keyword over the
    /// current XCUIScreen screenshot. For elements with no stable
    /// accessibilityIdentifier AND no a11y label (custom-drawn UI / 3rd
    /// party libs that bypass UIAccessibility). Adapter handles dispatch
    /// directly (find_by_text_ocr → IOHID synthesize at frame center),
    /// bypassing the standard resolver pipeline — `OcrText` never reaches
    /// resolver match arms. Locales are BCP-47 subtags; empty array
    /// defaults to adapter's `last_locale` (which itself defaults to "en").
    OcrText {
        /// Substring keyword to OCR-match against text observations.
        /// Case-insensitive substring match on `topCandidates(1)` of each
        /// `VNRecognizedTextObservation`.
        #[serde(rename = "ocrText", alias = "ocr_text")]
        ocr_text: String,
        /// BCP-47 language subtags for Apple Vision `recognitionLanguages`
        /// (e.g. `["en"]` / `["ja"]`). Empty = adapter fills from
        /// `last_locale`.
        #[serde(default)]
        locales: Vec<String>,
        /// Stacked spatial + index modifiers (mostly nth for ambiguity
        /// disambiguation when multiple text observations match).
        #[serde(flatten)]
        modifiers: Modifiers,
    },
    /// `{ anchored: { anchor: <selector>, dx: -0.15, dy: 0 } }` — sense
    /// layer L6. Anchor-relative coord for icon-only
    /// / pure-graphic elements (~15-20% of "lib without a11y" scenarios)
    /// where no sense layer can locate the target directly, but a STABLE
    /// nearby element (status label, header text, etc.) is sense-able.
    ///
    /// Resolution: adapter finds `anchor` via host-resolve → anchor center
    /// in normalized `[0, 1]` viewport coords → add `(dx, dy)` shift (also
    /// normalized — `dx: 0.15` = 15% of screen width to the right) → clamp
    /// to `[0, 1]` → IOHID synthesize via tap_at_norm_coord.
    ///
    /// Compared to `Selector::Anchor` (spatial-relation chain — "find a
    /// node near/below/leftOf `<anchor>`"), `AnchorRelative` is an escape
    /// hatch family (sibling to `tap_at_coord`) — the target itself
    /// has no a11y form, only the anchor does. The anchor is read through
    /// `smix_driver::locate_for` and the shifted point tapped with
    /// tap_at_coord, bypassing the resolver for the anchored form.
    AnchorRelative {
        /// Anchor selector — any other Selector form (Id / Text / Role /
        /// LocalizedText / etc.). Must resolve to exactly one node;
        /// adapter uses centroid.
        anchor: Box<Selector>,
        /// X shift from anchor center in viewport-normalized space
        /// (`dx: 0.15` = 15% of screen width to the right; `dx: -0.15`
        /// = 15% to the left).
        dx: f64,
        /// Y shift from anchor center in viewport-normalized space
        /// (`dy: 0.05` = 5% of screen height downward).
        dy: f64,
    },
    /// `{ point: [0.5, 0.9] }` — sense layer L7 (last-resort within a
    /// fallback chain). Direct viewport-normalized
    /// coord. Equivalent to `Step::TapAtPoint` for standalone use, but
    /// expressed as a Selector for uniform composition inside
    /// `Selector::Fallback { chain: Vec<Selector> }`. Adapter dispatches
    /// directly via tap_at_coord; never reaches resolver.
    Point {
        /// X in viewport-normalized [0, 1].
        nx: f64,
        /// Y in viewport-normalized [0, 1].
        ny: f64,
    },
    /// `{ fallback: [<selector1>, <selector2>, ...] }` — sense layer L7.
    /// Sequential resolution chain — adapter tries
    /// each sub-selector in order; first hit wins. Misses are recorded
    /// for AI-readable error report (`sense_layer` / `missing_id_hint` /
    /// `suggested_fixes`). On all-miss, surfaces ElementNotFound with a
    /// chain-trace hint listing every attempted layer.
    ///
    /// Composes L1-L7 into a single tapOn — typical pattern:
    /// ```yaml
    /// tapOn:
    ///   fallback:
    ///     - { id: "submit-btn" }                                # L1
    ///     - { localized_text: { en: "Submit", ja: "送信" } }   # L4
    ///     - { ocrText: "Submit" }                                # L5
    ///     - { anchored: { anchor: { id: "form-area" }, dx: 0.0, dy: 0.05 } }  # L6
    ///     - { point: [0.5, 0.9] }                                # L7
    /// ```
    /// Adapter dispatches each sub-selector through the standard run_tap
    /// path; chain element types are limited only by what run_tap can
    /// dispatch (any concrete Selector variant). Nesting Fallback inside
    /// Fallback is allowed but discouraged (no defined precedence beyond
    /// outer-then-inner).
    Fallback {
        /// Sequential chain of sub-selectors. First hit wins.
        fallback: Vec<Selector>,
    },
}

/// Newtype around `true` — used as the [`Selector::Focused`] discriminator.
/// Serializes/deserializes as the JSON literal `true`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct True(pub bool);

impl Default for True {
    fn default() -> Self {
        True(true)
    }
}
