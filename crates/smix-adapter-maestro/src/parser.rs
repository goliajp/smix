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
mod selector_keys;
mod selectors;
mod steps;
pub(crate) use args::*;
pub use header::*;
pub use selector_keys::*;
pub use selectors::*;
pub(crate) use steps::*;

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

/// Normalize verb name to maestro-canonical form
/// before dispatching. Consumer yaml may use either the maestro form
/// (`tapOn`, `assertVisible`) or the smix-canonical form (`tap`,
/// `expect`); this fn maps smix names back to maestro names so
/// `dispatch_step`'s existing match arms don't need modification.
///
/// Reviewer invariant: every new dispatch arm below must correspond to
/// a `smix_verbs::VERB_TABLE` entry (maestro name matches the arm).
/// Grep this fn for hardcoded strings; any hit that's not in
/// VERB_TABLE is a regression.
fn normalize_verb_name(key: &str) -> &str {
    // Fast path: maestro-canonical → identity
    if smix_verbs::find_by_maestro(key).is_some() {
        return key;
    }
    // smix-canonical → maestro-canonical
    if let Some(entry) = smix_verbs::find_by_smix(key) {
        // Skip identity entries (smix_name == maestro_name) — already
        // covered by the fast path above; falling here means the key
        // was actually smix-only. Return the maestro form.
        if entry.smix_name != entry.maestro_name {
            return entry.maestro_name;
        }
    }
    key // unknown; leave verbatim → dispatch_step will emit UnsupportedCommand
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

fn dispatch_step(key: &str, value: &Value) -> Result<Step, ParseError> {
    let check = if key == "expect" {
        key
    } else {
        normalize_verb_name(key)
    };
    if let Some(step) = optional_check(check, value)? {
        return Ok(step);
    }
    // Polymorphic-dispatch keys must route BEFORE
    // verb-name normalization. `expect` maps to `assertVisible` in
    // smix_verbs but the parser routes it based on subkeys
    // (signal / signals / logClean / else assertVisible fallback);
    // if we normalize first we lose the routing.
    if key == "expect" {
        return parse_expect(value);
    }
    let key = normalize_verb_name(key);
    match key {
        "tapOn" => parse_tap_on(value),
        "waitForAnimationToEnd" => parse_wait_for_animation_to_end(value),
        "extendedWaitUntil" => stays::parse_extended_wait_until(value),
        "assertVisible" => parse_assert_visible(value),
        "inputText" => parse_input_text(value),
        "pressKey" => parse_press_key(value),
        // maestro writes the key into the verb. smix runs maestro flows as
        // they are, so `- back` has to work here and not only after a
        // migrate — VERB_TABLE renames it to pressKey, and the row is the
        // only thing that said what it presses.
        "back" => parse_back(value),
        "runFlow" => parse_run_flow(value),
        "scrollUntilVisible" => parse_scroll_until_visible(value),
        "eraseText" => parse_erase_text(value),
        "swipe" => parse_swipe(value),
        "pinch" => crate::pinch::parse(value),
        "drag" => crate::drag::parse(value),
        "hoverOn" => crate::hover::parse_on(value),
        "rightClickOn" => crate::mouse::parse_right_click(value),
        "mouseWheel" => crate::mouse::parse_wheel(value),
        "mouseDrag" => crate::mouse::parse_drag(value),
        "hoverAway" => crate::hover::parse_away(value),
        "setWindowSize" => crate::window_size::parse(value),
        "launchApp" => parse_launch_app(value),
        "openLink" => parse_open_link(value),
        "sendPush" => crate::send_push::parse(value),
        "stopApp" => Ok(Step::StopApp),
        // Session-scoped in-place data clear. Accepts either:
        //   - clearAppData                         (bare)
        //   - clearAppData:
        //       launchArgs: ["-EXInternalMetroPort", "8081"]
        //       launchEnv:
        //         EX_DEV_CLIENT_METRO_URL: "http://localhost:8081"
        //
        // launchArgs/launchEnv are forwarded to the runner-side launch
        // step inside clearAppData: the Expo SDK 57 dev-launcher
        // server picker stopped auto-navigating on a URL scheme, so
        // launch args are how the metro target reaches it.
        "clearAppData" => parse_clear_app_data(value),
        // URL-scheme JS-wipe. Bare short-form
        // (`resetAppData: 'url'`) OR map-form (with waitFor + timeout).
        "resetAppData" => parse_reset_app_data(value),
        "clearUserDefaults" => parse_clear_user_defaults(value),
        // 7 ⊘ adapter-only-gap wires.
        "scroll" => Ok(Step::Scroll),
        "hideKeyboard" => Ok(Step::HideKeyboard),
        "assertNotVisible" => parse_assert_not_visible(value),
        "killApp" => parse_kill_app(value),
        "clearState" => parse_clear_state(value),
        "clearKeychain" => Ok(Step::ClearKeychain),
        "takeScreenshot" => parse_take_screenshot(value),
        // Clipboard surface + interaction (doubleTap / longPress).
        "setClipboard" => parse_set_clipboard(value),
        "pasteText" => parse_paste_text(value),
        "copyTextFrom" => parse_copy_text_from(value),
        "rememberBounds" => parse_remember_bounds(value),
        "assertBoundsUnchanged" => parse_assert_bounds_unchanged(value),
        "neverVisible" => parse_never_visible(value),
        "stays" => stays::parse_stays(value),
        "doubleTapOn" => parse_double_tap_on(value),
        "repeatTap" => parse_repeat_tap(value),
        "longPressOn" => parse_long_press_on(value),
        // Flow gap.
        "assertTrue" => parse_assert_true(value),
        "repeat" => parse_repeat(value),
        "retry" => parse_retry(value),
        "runScript" => parse_run_script(value),
        "evalScript" => parse_eval_script(value),
        // Webview JS eval via fixture-side debug bridge.
        "webview_eval" | "webviewEval" | "webViewEval" => parse_webview_eval(value),
        // Device + Media gap.
        "setLocation" => parse_set_location(value),
        "clearLocation" => parse_clear_location(value),
        "travel" => parse_travel(value),
        "setPermissions" => parse_set_permissions(value),
        "addMedia" => parse_add_media(value),
        "setOrientation" => parse_set_orientation(value),
        "setPosture" => device::parse_set_posture(value),
        "rotateCrown" => device::parse_rotate_crown(value),
        "setEnvironment" => environment::parse_set_environment(value),
        "startRecording" => parse_start_recording(value),
        "stopRecording" => Ok(Step::StopRecording),
        // Visual regression.
        "assertScreenshot" => parse_assert_screenshot(value),
        "assertVideoPlaying" => video::parse_assert_video(value, true),
        "assertVideoFrozen" => video::parse_assert_video(value, false),
        // The AI tier. Gated at parse time — see `ai_gate`.
        "assertCondition" | "assertWithAI" => {
            ai_gate("assertCondition")?;
            parse_assert_condition(value)
        }
        "extractWithAI" | "extractTextWithAI" => {
            ai_gate("extractWithAI")?;
            parse_extract_with_ai(value)
        }
        // Expect.signal / expect.signals / expect.logClean.
        // The `expect` key here means the maestro `expect:` verb (currently
        // aliased to assertVisible in maestro). We route to the signal
        // parser when the value has `signal:` / `signals:` / `logClean:`
        // subkeys; otherwise fall through to assertVisible for backward
        // compat.
        "expect" => parse_expect(value),
        "expectLogClean" => Ok(Step::ExpectLogClean),
        // Fixture chip verb.
        "fixture" => parse_fixture(value),
        other => Err(ParseError::UnsupportedCommand(other.to_string())),
    }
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
