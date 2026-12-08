//! Hand-written maestro yaml → [`Flow`] parser.
//!
//! Hand-written because each command key is the discriminator and one key
//! (`tapOn`) takes a scalar or a map: `serde(untagged)` would be ambiguous
//! or swallow malformed input, where walking the `serde_norway::Value`
//! gives a precise [`ParseError`] for every bad shape.

use crate::{BlockOptions, Flow, FlowCondition, MaestroPermissionAction, ParseError, Step};
use serde::Deserialize;
use serde_norway::Value;
use smix_selector::{Modifiers, Pattern, Role, Selector};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod device;
mod modifiers;
use modifiers::modifiers_from;
mod environment;
mod stays;
mod video;

mod args;
mod header;
mod keys;
mod selector_keys;
mod selectors;
mod steps;
mod typed;
pub(crate) use args::*;
pub use header::*;
pub(crate) use keys::*;
pub use selector_keys::*;
pub use selectors::*;
pub(crate) use steps::*;
pub(crate) use typed::*;

// Env-var opt-in for the bare-string auto-OCR desugar.
// Reading the env at parse time (not at run time) keeps the emitted
// Selector shape stable across a flow — you can't have "sometimes
// this yaml parses to Text, sometimes to Fallback" depending on
// runtime state, which would violate the parser's determinism
// contract. Consumer sets `SMIX_AUTO_OCR_FALLBACK=1` in the shell
// environment before invoking `smix run`. Reset by unsetting the var
// or setting it to any value other than `1` / `true`.
std::thread_local! {
    // Test seam. Process env is process-global while cargo
    // runs tests on parallel threads: a test toggling
    // SMIX_AUTO_OCR_FALLBACK via set_var races every OTHER test that
    // parses a bare-string selector on a sibling thread (their parse
    // output flips between Text and Fallback mid-run). The thread-local
    // override lets tests pin the decision for their own thread only,
    // never touching process env. `None` (the always-default outside
    // tests) falls through to the env read.
    static AUTO_OCR_FALLBACK_OVERRIDE: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// Pin the auto-OCR-fallback decision for the current thread (bypasses
/// the `SMIX_AUTO_OCR_FALLBACK` env read). Pass `None` to restore
/// env-driven behaviour. Also the injection seam `run_flow` uses to feed
/// the CLI-resolved `.smix/config.yaml switches.autoOcrFallback` value in
/// production — set immediately before parse with no intervening await,
/// so the thread-local lands on the parsing thread. Not part of the
/// stable public API surface.
#[doc(hidden)]
pub fn set_auto_ocr_fallback_override(v: Option<bool>) {
    AUTO_OCR_FALLBACK_OVERRIDE.with(|c| c.set(v));
}

fn auto_ocr_fallback_enabled() -> bool {
    if let Some(v) = AUTO_OCR_FALLBACK_OVERRIDE.with(|c| c.get()) {
        return v;
    }
    matches!(
        std::env::var("SMIX_AUTO_OCR_FALLBACK").ok().as_deref(),
        Some("1" | "true" | "TRUE" | "yes")
    )
}

// The AI-assertion tier stays off unless a run asks for it. Its verdicts come
// from a local `claude` CLI, so they cost a model call and are not
// reproducible — a flow should not reach for that by accident. The gate is
// read at parse time so an un-opted-in flow fails before a device is touched,
// rather than halfway through a run.
std::thread_local! {
    // Test seam, for the same reason as AUTO_OCR_FALLBACK_OVERRIDE: process
    // env is global while cargo runs tests across threads.
    static AI_ASSERTIONS_OVERRIDE: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// Pin the AI-assertion gate for the current thread (bypasses the
/// `SMIX_ENABLE_AI_ASSERTIONS` env read). Pass `None` to restore
/// env-driven behaviour. Also the injection seam `run_flow` uses to feed
/// the CLI-resolved `.smix/config.yaml switches.enableAiAssertions` value
/// in production — set immediately before parse with no intervening
/// await. Not part of the stable public API surface.
#[doc(hidden)]
pub fn set_ai_assertions_override(v: Option<bool>) {
    AI_ASSERTIONS_OVERRIDE.with(|c| c.set(v));
}

fn ai_assertions_enabled() -> bool {
    if let Some(v) = AI_ASSERTIONS_OVERRIDE.with(|c| c.get()) {
        return v;
    }
    matches!(
        std::env::var("SMIX_ENABLE_AI_ASSERTIONS").ok().as_deref(),
        Some("1" | "true" | "TRUE" | "yes")
    )
}

fn ai_gate(verb: &str) -> Result<(), ParseError> {
    if ai_assertions_enabled() {
        return Ok(());
    }
    Err(ParseError::InvalidValue {
        field: verb.into(),
        reason: "the AI-assertion tier is off. It judges the screen with a local `claude` CLI, so \
                 a verdict costs a model call and is not reproducible run to run. Turn it on \
                 deliberately with SMIX_ENABLE_AI_ASSERTIONS=1"
            .into(),
    })
}

// What a flow can write, form by form. The gate that reads these is
// `scripts/dev/selector-surface-scan.py`; `none` needs its reason,
// because "not listed" and "decided against" read the same in a diff.
// selector-surface: Text — `text:` in a selector map, or the bare scalar form
// selector-surface: Id — `id:` — the form every guide leads with
// selector-surface: Label — `label:` matched exactly
// selector-surface: Role — `role:` read through role_from_name, plus `name:` to narrow it
// selector-surface: Focused — none, no selector key — it is the implicit target of the scalar `inputText` form, not something a flow names
// selector-surface: Anchor — none, the spatial-relation chain has no yaml form; `anchored` is AnchorRelative, a different thing
// selector-surface: LocalizedText — `localizedText:` with its locales
// selector-surface: OcrText — `ocrText:` — the vision path, last before a coordinate
// selector-surface-field: OcrText.locales — `locales:` beside `ocrText:`, best first
// selector-surface-field: Role.name — `name:` beside `role:`, which narrows it
// selector-surface: AnchorRelative — `anchored:` (alias `anchorRelative:`), an offset from something that can be named
// selector-surface: Point — `point:` — `"50%,80%"` or `"0.5,0.8"`, dispatched by Step::TapAtPoint
// selector-surface: Fallback — `fallback:` — a chain tried in order, dispatched element by element

/// A verb's maestro spelling, which is the one the rows are keyed by. A
/// flow may write either (`tapOn` or `tap`).
fn normalize_verb_name(key: &str) -> &str {
    if smix_verbs::find_by_maestro(key).is_some() {
        return key;
    }
    match smix_verbs::find_by_smix(key) {
        Some(entry) => entry.maestro_name,
        // unknown: dispatch_step refuses it by this spelling
        None => key,
    }
}

/// `optional:` on a check with no field for it: parsed without it, wrapped.
fn optional_check(key: &str, value: &Value) -> Result<Option<Step>, ParseError> {
    const CHECKS: &[&str] = &[
        "expect",
        "assertVisible",
        "assertNotVisible",
        "extendedWaitUntil",
    ];
    let optional = Value::String("optional".into());
    let Some(map) = value
        .as_mapping()
        .filter(|m| CHECKS.contains(&key) && m.contains_key(&optional))
    else {
        return Ok(None);
    };
    let on = map[&optional]
        .as_bool()
        .ok_or_else(|| ParseError::InvalidValue {
            field: format!("{key}.optional"),
            reason: format!("expected true or false, got {:?}", map[&optional]),
        })?;
    let mut rest = map.clone();
    rest.remove(&optional);
    let step = dispatch_step(key, &Value::Mapping(rest))?;
    Ok(Some(if on {
        Step::Optional(Box::new(step))
    } else {
        step
    }))
}

type ParseStep = fn(&Value) -> Result<Step, ParseError>;

/// One row per verb: the parser its value goes to. What the value may be
/// — the forms it takes, the keys of its mapping, the keys refused by name
/// — is the row of the same name in `smix_verbs::VERB_KEYS`, and
/// [`check_value`] holds the value to it before the parser is called.
const DISPATCH: &[(&str, ParseStep)] = &[
    ("tapOn", parse_tap_on),
    ("doubleTapOn", parse_double_tap_on),
    ("longPressOn", parse_long_press_on),
    ("repeatTap", parse_repeat_tap),
    ("inputText", parse_input_text),
    ("eraseText", parse_erase_text),
    ("pasteText", parse_paste_text),
    ("setClipboard", parse_set_clipboard),
    ("copyTextFrom", parse_copy_text_from),
    ("assertVisible", parse_assert_visible),
    ("assertNotVisible", parse_assert_not_visible),
    ("extendedWaitUntil", stays::parse_extended_wait_until),
    ("assertTrue", parse_assert_true),
    ("assertScreenshot", parse_assert_screenshot),
    ("assertVideoPlaying", |v| video::parse_assert_video(v, true)),
    ("assertVideoFrozen", |v| video::parse_assert_video(v, false)),
    ("rememberBounds", parse_remember_bounds),
    ("assertBoundsUnchanged", parse_assert_bounds_unchanged),
    ("neverVisible", parse_never_visible),
    ("stays", stays::parse_stays),
    ("assertWithAI", parse_assert_condition),
    ("extractTextWithAI", parse_extract_with_ai),
    ("runFlow", parse_run_flow),
    ("retry", parse_retry),
    ("repeat", parse_repeat),
    ("pressKey", parse_press_key),
    // maestro writes the key into the verb, and smix runs maestro flows as
    // they are, so `- back` works here and not only after a migrate
    ("back", parse_back),
    ("launchApp", parse_launch_app),
    ("stopApp", parse_stop_app),
    ("killApp", parse_kill_app),
    ("clearState", parse_clear_state),
    ("clearKeychain", |_| Ok(Step::ClearKeychain)),
    ("takeScreenshot", parse_take_screenshot),
    ("startRecording", parse_start_recording),
    ("stopRecording", |_| Ok(Step::StopRecording)),
    ("addMedia", parse_add_media),
    ("scroll", |_| Ok(Step::Scroll)),
    ("scrollUntilVisible", parse_scroll_until_visible),
    ("swipe", parse_swipe),
    ("pinch", crate::pinch::parse),
    ("drag", crate::drag::parse),
    ("hoverOn", crate::hover::parse_on),
    ("hoverAway", |_| Ok(Step::HoverAway)),
    ("rightClickOn", crate::mouse::parse_right_click),
    ("mouseWheel", crate::mouse::parse_wheel),
    ("mouseDrag", crate::mouse::parse_drag),
    ("hideKeyboard", |_| Ok(Step::HideKeyboard)),
    ("openLink", parse_open_link),
    ("sendPush", crate::send_push::parse),
    ("setLocation", parse_set_location),
    ("travel", parse_travel),
    ("clearLocation", |_| Ok(Step::ClearLocation)),
    ("setPermissions", parse_set_permissions),
    ("setOrientation", parse_set_orientation),
    ("setPosture", device::parse_set_posture),
    ("setEnvironment", environment::parse_set_environment),
    ("rotateCrown", device::parse_rotate_crown),
    ("setWindowSize", crate::window_size::parse),
    ("webview_eval", parse_webview_eval),
    ("webViewEval", parse_webview_eval),
    ("webviewEval", parse_webview_eval),
    ("fixture", parse_fixture),
    // routed by its sub-keys (signal / signals / logClean / visible /
    // notVisible), and a selector without any of them
    ("expect", parse_expect),
    ("waitForAnimationToEnd", parse_wait_for_animation_to_end),
    ("clearAppData", parse_clear_app_data),
    ("resetAppData", parse_reset_app_data),
    ("clearUserDefaults", parse_clear_user_defaults),
    ("expectLogClean", |_| Ok(Step::ExpectLogClean)),
    ("runScript", parse_run_script),
    ("evalScript", parse_eval_script),
];

/// The verbs whose verdict is a model's, gated at parse time — see `ai_gate`.
const AI_TIER: &[(&str, &str)] = &[
    ("assertWithAI", "assertCondition"),
    ("extractTextWithAI", "extractWithAI"),
];

/// Every verb the parser dispatches, by its maestro spelling.
#[doc(hidden)]
pub fn dispatched_verbs() -> Vec<&'static str> {
    DISPATCH.iter().map(|(verb, _)| *verb).collect()
}

/// An error about `verb`'s value, said under the spelling the flow wrote:
/// a flow with `terminate: {}` reads `terminate.appId`, not `killApp.appId`.
fn respelled(e: ParseError, verb: &str, written: &str) -> ParseError {
    let spell = |field: String| match field.strip_prefix(verb) {
        Some(rest) if rest.is_empty() || rest.starts_with('.') => format!("{written}{rest}"),
        _ => field,
    };
    match e {
        ParseError::InvalidValue { field, reason } => ParseError::InvalidValue {
            field: spell(field),
            reason,
        },
        ParseError::MissingField(field) => ParseError::MissingField(spell(field)),
        other @ (ParseError::Io(_)
        | ParseError::Yaml(_)
        | ParseError::UnsupportedCommand(_)
        | ParseError::RunFlowCycle { .. }) => other,
    }
}

pub(crate) fn dispatch_step(key: &str, value: &Value) -> Result<Step, ParseError> {
    let verb = match key {
        // the smix spelling of `assertVisible`, and a verb of its own with
        // more forms; its own row is the one that reads them
        "expect" => key,
        // smix's one name for maestro's two: bare it is one swipe, with an
        // `element` it scrolls until that element shows
        "scroll" if value.get("element").is_some() => "scrollUntilVisible",
        _ => normalize_verb_name(key),
    };
    let parse = DISPATCH.iter().find(|(name, _)| *name == verb);
    let (Some(row), Some((_, parse))) = (smix_verbs::verb_keys(verb), parse) else {
        return Err(ParseError::UnsupportedCommand(verb.to_string()));
    };
    if let Some((_, smix_name)) = AI_TIER.iter().find(|(name, _)| *name == verb) {
        ai_gate(smix_name)?;
    }
    check_value(row, key, value)?;
    let step = match optional_check(verb, value) {
        Ok(Some(step)) => Ok(step),
        Ok(None) => parse(value),
        Err(e) => Err(e),
    };
    step.map_err(|e| respelled(e, verb, key))
}

fn parse_step_item(item: &Value) -> Result<Step, ParseError> {
    // Bare scalar like `- waitForAnimationToEnd` is a single-key with
    // null value once parsed.
    if let Some(s) = item.as_str() {
        return dispatch_step(s, &Value::Null);
    }
    let map = item.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "<step>".into(),
        reason: format!("expected a single-key mapping or scalar, got {item:?}"),
    })?;
    if map.len() != 1 {
        return Err(ParseError::InvalidValue {
            field: "<step>".into(),
            reason: format!("expected exactly one command key, got {} keys", map.len()),
        });
    }
    let (k, v) = map.iter().next().expect("len == 1 above");
    let key = k.as_str().ok_or_else(|| ParseError::InvalidValue {
        field: "<step>".into(),
        reason: "command key must be a string".into(),
    })?;
    dispatch_step(key, v)
}
