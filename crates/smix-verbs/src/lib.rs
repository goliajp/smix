//! smix-verbs — canonical verb table.
//!
//! # Reviewer invariant
//!
//! A new yaml verb lands here first, in [`VERB_TABLE`]: the parser accepts
//! both its names and `smix migrate` handles the rename from this entry.
//!
//! A static table of entries, each with its maestro name and smix name
//! (the same string when they agree), a category, and the verb's primary
//! yaml shape.
//!
//! # What this table does and does not guarantee
//!
//! Membership is enforced: a test in `smix-adapter-maestro` fails if the
//! parser dispatches a verb with no [`VerbEntry`], so the table cannot
//! silently fall behind the parser again.
//!
//! `arg_shape` is **not** enforced, and cannot be. Many verbs accept more
//! than one shape — `waitForAnimationToEnd` takes bare, numeric, and
//! `{ timeout }` — while [`ArgShape`] holds a single value. Teaching it
//! unions would mean encoding the yaml grammar in an enum that exists to
//! label rows. So it names the shape a reader should expect first, and the
//! parser remains the authority on what actually parses.

#![forbid(unsafe_code)]

mod table;
pub use table::VERB_TABLE;

/// Keys a selector mapping may carry in yaml.
///
/// The parser refuses anything else and `smix migrate` warns about it, so
/// both read this one list (once they did not, and a flow with `enabled:`
/// migrated cleanly and then failed to parse). Selector discriminators,
/// spatial modifiers, and the per-verb options riding in the same mapping.
pub const SELECTOR_KEYS: &[&str] = &[
    // discriminators
    "text",
    "id",
    "label",
    "role",
    "name",
    "point",
    "localized_text",
    "localizedText",
    "ocrText",
    "anchored",
    "anchorRelative",
    "fallback",
    "focused",
    // spatial + positional modifiers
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
    // the element's own state
    "enabled",
    "selected",
    "checked",
    // per-verb options sharing the mapping
    "optional",
    "dispatch",
    "pattern",
    "recognition_level",
    "locales",
    "timeout",
    "requireOnScreen",
    "duration",
    // repeatTap
    "times",
    "intervalMs",
    "holdMs",
    // longPressOn
    "captureDuring",
];

/// The keys that each name a *base* selector form — the thing being
/// matched, as opposed to a modifier narrowing it. Two in one map are a
/// conjunction, as in maestro.
///
/// `role` is absent on purpose: `role: button` + `name: "OK"` is one form
/// in two keys, `name` only a qualifier on it.
pub const BASE_SELECTOR_KEYS: &[&str] = &[
    "text",
    "id",
    "label",
    "point",
    "localized_text",
    "localizedText",
    "ocrText",
    "anchored",
    "anchorRelative",
    "fallback",
    "focused",
];

/// One verb in the canonical table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerbEntry {
    /// Maestro yaml surface name (`tapOn`, `assertVisible`, ...).
    pub maestro_name: &'static str,
    /// smix-canonical surface name (`tap`, `expect`, ...).
    pub smix_name: &'static str,
    /// Grouping category. Used by the future cross-platform parity
    /// audit table.
    pub category: VerbCategory,
    /// Shape of the argument — informational; used by codemod's
    /// argument transform lookup + parser's shape validation.
    pub arg_shape: ArgShape,
}

/// Semantic grouping for a verb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerbCategory {
    /// Tap-family (tap, tapOn, doubleTap, longPress, tapByCoord).
    Tap,
    /// Text-input family (inputText / fill, eraseText / clear,
    /// pasteText, setClipboard).
    Input,
    /// Assertion / expectation (assertVisible / expect,
    /// assertNotVisible, assertTrue, extendedWaitUntil, expect.signal).
    Assert,
    /// Navigation / control flow (runFlow, retry, repeat,
    /// pressKey, back).
    ControlFlow,
    /// App lifecycle (launchApp, stopApp / terminate, killApp,
    /// clearState / reset, clearKeychain / resetKeychain).
    Lifecycle,
    /// Screen / media (takeScreenshot, assertScreenshot,
    /// startRecording, stopRecording, addMedia).
    Media,
    /// Gesture / motion (scroll, scrollUntilVisible, swipe,
    /// swipeOnce, hideKeyboard).
    Gesture,
    /// Device-level control (openLink / openUrl, setLocation,
    /// travel, setPermissions, setOrientation).
    Device,
    /// smix-native extensions (ocrText, anchorRelative, tapById,
    /// fixture, webviewEval).
    SmixNative,
    /// Utility / diagnostic (waitForAnimationToEnd, evalScript,
    /// copyTextFrom, assertWithAI).
    Utility,
}

/// A verb's primary yaml argument shape.
///
/// One value per verb, so a verb accepting several shapes is recorded by
/// its most common one — see the crate header. The parser decides what
/// actually parses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgShape {
    /// No argument (`- back`, `- stopApp`, `- waitForAnimationToEnd`).
    None,
    /// Bare string (`- inputText: hello`, `- pressKey: enter`).
    BareString,
    /// Selector — short-form string OR long-form mapping
    /// (`{ text | id | label ... }`).
    Selector,
    /// Mapping with domain-specific keys (`launchApp`, `extendedWaitUntil`,
    /// `assertScreenshot`, `expect.signal`).
    Mapping,
    /// Path string (`- runFlow: path/to.yaml`).
    Path,
    /// Coordinate pair or normalized 0..1 point
    /// (`tapOn: { point: "X%,Y%" }`).
    Coord,
    /// Integer count (`eraseText: 5`).
    Integer,
}

/// Look up a verb entry by its maestro-canonical name.
pub fn find_by_maestro(name: &str) -> Option<&'static VerbEntry> {
    VERB_TABLE.iter().find(|e| e.maestro_name == name)
}

/// Look up a verb entry by its smix-canonical name. May return
/// multiple different entries because smix names are not unique
/// (e.g. `pressKey` is the smix name for both `pressKey` and
/// `back`); we return the first match. Consumers that need
/// disambiguation should use [`find_by_maestro`] or scan
/// [`VERB_TABLE`] directly.
pub fn find_by_smix(name: &str) -> Option<&'static VerbEntry> {
    VERB_TABLE.iter().find(|e| e.smix_name == name)
}

/// True if `name` matches either the maestro or smix form of any
/// known verb.
pub fn is_known_verb(name: &str) -> bool {
    find_by_maestro(name).is_some() || find_by_smix(name).is_some()
}

/// Return every entry in a given category. Iteration order is the
/// insertion order in [`VERB_TABLE`].
pub fn verbs_in_category(category: VerbCategory) -> impl Iterator<Item = &'static VerbEntry> {
    VERB_TABLE.iter().filter(move |e| e.category == category)
}

#[cfg(test)]
mod tests;
