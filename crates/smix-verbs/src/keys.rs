//! What a flow file may hold, key by key: the header, a selector, and one
//! row per verb.
//!
//! The parser reads every refusal from here and `smix migrate` reads the
//! same rows, so a key is accepted, refused by name, or unknown in exactly
//! one place.

/// A key that is written elsewhere (maestro, or another verb) and that smix
/// does not take here, with what to write instead.
pub type Refusal = (&'static str, &'static str);

/// The keys a flow's header document may carry.
pub const HEADER_KEYS: &[&str] = &["appId", "app", "steps"];

/// maestro's header keys smix does not act on.
pub const HEADER_REFUSED: &[Refusal] = &[
    (
        "name",
        "maestro's display name for the flow; smix names a flow by its file path. Drop the key",
    ),
    (
        "tags",
        "maestro selects flows by tag; smix runs the files it is given — pass the paths (or a \
         directory) to `smix run`. Drop the key",
    ),
    (
        "env",
        "maestro's flow-wide variables; smix takes them from the command line — \
         `smix run --env NAME=value` — or for one block with `runFlow: { env: { … } }`",
    ),
    (
        "onFlowStart",
        "smix has no flow hooks; put these steps first in the step list, or run them with \
         `- runFlow: <file>` as the first step",
    ),
    (
        "onFlowComplete",
        "smix has no flow hooks, and steps after a failure do not run; put these steps last \
         in the step list, and do device cleanup outside the flow (`smix cleanup`)",
    ),
    (
        "jsEngine",
        "smix has no JS runtime, so there is no engine to choose. Drop the key",
    ),
    (
        "ext",
        "maestro's extension block; smix reads no extensions. Drop the key",
    ),
];

/// The keys a selector mapping may carry: what names the element, where it
/// stands, which of several it is, and the state it is in.
pub const SELECTOR_KEYS: &[&str] = &[
    "text",
    "id",
    "label",
    "role",
    "name",
    "localized_text",
    "localizedText",
    "ocrText",
    "locales",
    "anchored",
    "anchorRelative",
    "fallback",
    "near",
    "below",
    "above",
    "leftOf",
    "rightOf",
    "inside",
    "ancestor",
    "nth",
    "index",
    "first",
    "last",
    "enabled",
    "selected",
    "checked",
];

/// Keys a selector is given elsewhere and smix does not take in one. A
/// verb's own keys are looked up first, so `point` is refused here and
/// read by `tapOn`.
pub const SELECTOR_REFUSED: &[Refusal] = &[
    (
        "childOf",
        "maestro's parent filter; smix writes it `inside: <selector>` (the element sits in \
         the named one's box) or `ancestor: <selector>` (it is anywhere in the named one's \
         subtree)",
    ),
    (
        "containsChild",
        "smix selects an element by what it is, not by what it contains: name the child and \
         narrow it with `inside:` or `ancestor:`, or give the container an id",
    ),
    (
        "containsDescendants",
        "smix selects an element by what it is, not by what it contains: name the \
         descendant and narrow it with `ancestor:`, or give the container an id",
    ),
    (
        "traits",
        "smix does not classify elements by maestro's traits (`text`, `long-text`, \
         `square`); name the element by `id`, `label`, `role` or `text`",
    ),
    (
        "width",
        "smix does not select by size; name the element by `id`, `label`, `role` or `text` \
         and narrow it with `near` / `below` / `inside` / `nth`",
    ),
    (
        "height",
        "smix does not select by size; name the element by `id`, `label`, `role` or `text` \
         and narrow it with `near` / `below` / `inside` / `nth`",
    ),
    (
        "tolerance",
        "it only goes with maestro's `width` / `height`, and smix does not select by size. \
         Drop the key",
    ),
    (
        "css",
        "a CSS selector addresses a web page's DOM, and the flow language has no structural \
         selectors (css, xpath); name the element by `id`, `label`, `role` or `text`",
    ),
    (
        "focused",
        "the focused field is not named in a flow: the scalar `inputText: <text>` types into \
         it, and `pressKey` goes to it. Drop the key",
    ),
    (
        "point",
        "a point is a place, not an element; it goes in `tapOn`, `longPressOn`, an end of \
         `drag`, or last in a `fallback:` chain",
    ),
    (
        "timeout",
        "a selector does not wait; to wait for the element write \
         `extendedWaitUntil: { visible: <selector>, timeout: <ms> }`",
    ),
    (
        "timeoutMs",
        "a selector does not wait; to wait for the element write \
         `extendedWaitUntil: { visible: <selector>, timeout: <ms> }`",
    ),
    (
        "optional",
        "this verb does not carry out `optional`; wrap the step — \
         `runFlow: { optional: true, commands: [ … ] }`",
    ),
    (
        "dispatch",
        "the tap mechanism is `tapOn`'s to choose; it does not apply to this verb. Drop the key",
    ),
    (
        "duration",
        "the hold time is `longPressOn`'s; it does not apply to this verb. Drop the key",
    ),
    (
        "captureDuring",
        "frames during a hold are `longPressOn`'s; it does not apply to this verb. Drop the key",
    ),
    (
        "times",
        "a tap count is `repeatTap`'s (`repeatTap: { <selector>, times: N }`); it does not \
         apply to this verb",
    ),
    (
        "intervalMs",
        "the gap between taps is `repeatTap`'s; it does not apply to this verb. Drop the key",
    ),
    (
        "holdMs",
        "the hold of each tap is `repeatTap`'s; it does not apply to this verb. Drop the key",
    ),
    (
        "recognition_level",
        "smix reads text off the screen at one recognition level and has none to choose. \
         Drop the key",
    ),
    (
        "pattern",
        "a regex is written in the text itself — `text: { regex: \"…\" }`, or alternatives \
         with `|`. Drop the key",
    ),
    (
        "requireOnScreen",
        "every selector already requires the element to be on screen. Drop the key",
    ),
    (
        "retryTapIfNoChange",
        "maestro taps again when the screen did not change; smix names the effect to wait \
         for — `tapOn: { <selector>, until: { visible: <selector> }, retries: N }`",
    ),
    (
        "waitToSettleTimeoutMs",
        "maestro's wait for the screen to settle after the action; smix waits for a named \
         effect — `tapOn: { <selector>, until: { visible | notVisible: <selector> }, \
         within: <ms> }` — or use `waitForAnimationToEnd: <ms>` as the next step",
    ),
];

/// maestro's per-step keys, refused on a verb that takes no selector and
/// does not carry them out. (Where a selector goes, `label` is the element's
/// accessibility label and `optional` is refused as a selector key.)
pub const STEP_REFUSED: &[Refusal] = &[
    (
        "label",
        "maestro's per-step label; this verb reports under its own name and does not take \
         one. Drop the key",
    ),
    (
        "optional",
        "this verb does not carry out `optional`; wrap the step — \
         `runFlow: { optional: true, commands: [ … ] }`",
    ),
];

/// The keys a verb's mapping value may carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    /// The verb takes no mapping.
    None,
    /// Exactly these.
    Only(&'static [&'static str]),
    /// A selector's keys ([`SELECTOR_KEYS`]) and these of the verb's own.
    Selector(&'static [&'static str]),
    /// The keys are data the verb reads one by one; the sentence says what
    /// they name.
    Open(&'static str),
}

/// One verb's value: the forms it takes and the keys of its mapping form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerbKeys {
    /// The verb as the parser dispatches it (maestro's spelling).
    pub verb: &'static str,
    /// `- verb` with no value.
    pub bare: bool,
    /// `- verb: <string | number | boolean>`.
    pub scalar: bool,
    /// `- verb: [ … ]`.
    pub list: bool,
    /// The keys of `- verb: { … }`.
    pub keys: Keys,
    /// Keys refused by name on this verb, each with what to write instead.
    pub refused: &'static [Refusal],
    /// What the verb takes, said when it is handed a form it does not.
    pub takes: &'static str,
}

impl VerbKeys {
    /// Every key the verb's mapping form reads; empty for [`Keys::None`]
    /// and [`Keys::Open`].
    pub fn known(&self) -> Vec<&'static str> {
        match self.keys {
            Keys::None | Keys::Open(_) => Vec::new(),
            Keys::Only(own) => own.to_vec(),
            Keys::Selector(own) => SELECTOR_KEYS.iter().chain(own).copied().collect(),
        }
    }

    /// The verb's own keys: its mapping keys that are not a selector's.
    pub fn own(&self) -> &'static [&'static str] {
        match self.keys {
            Keys::None | Keys::Open(_) => &[],
            Keys::Only(own) | Keys::Selector(own) => own,
        }
    }

    /// Every key refused by name on this verb, the verb's own refusals
    /// first: a key in two lists gets the first sentence.
    pub fn refusals(&self) -> Vec<Refusal> {
        let shared: &[Refusal] = match self.keys {
            Keys::Open(_) => &[],
            Keys::None | Keys::Only(_) => STEP_REFUSED,
            Keys::Selector(_) => SELECTOR_REFUSED,
        };
        let known = self.known();
        let mut out: Vec<Refusal> = Vec::new();
        for r in self.refused.iter().chain(shared) {
            if !known.contains(&r.0) && !out.iter().any(|o| o.0 == r.0) {
                out.push(*r);
            }
        }
        out
    }

    /// The forms the value takes, as the reference names them.
    pub fn forms(&self) -> Vec<&'static str> {
        let flags = [
            (self.bare, "nothing"),
            (self.scalar, "scalar"),
            (self.list, "list"),
        ];
        let mut forms: Vec<&str> = flags.iter().filter(|f| f.0).map(|f| f.1).collect();
        match self.keys {
            Keys::None => {}
            Keys::Only(_) => forms.push("mapping"),
            Keys::Selector(_) => forms.push("selector"),
            Keys::Open(_) => forms.push("open"),
        }
        forms
    }

    /// True when the verb takes nothing at all.
    pub fn takes_nothing(&self) -> bool {
        self.bare && !self.scalar && !self.list && self.keys == Keys::None
    }
}

/// Look up a verb's row by the name the parser dispatches.
pub fn verb_keys(verb: &str) -> Option<&'static VerbKeys> {
    crate::VERB_KEYS.iter().find(|r| r.verb == verb)
}
