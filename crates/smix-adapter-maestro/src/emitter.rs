//! `Step` → maestro yaml — the inverse of [`crate::parse_flow_yaml`].
//!
//! Hand-built like the parser: each variant produces the maestro-form
//! yaml AST node the parser reads back, so a `Vec<Step>` round-trips to
//! itself. `Step`'s camelCase serde form is NOT the parser's read shape
//! (`tapOn`'s scalar/map split, `inputText`'s two arms, the
//! `visible`/`notVisible` selection), so serde cannot round-trip for
//! free — the shapes are constructed here to match the parser 1:1.
//!
//! Coverage is the round-trip core set. A variant outside it, or a
//! selector maestro yaml has no faithful spelling for, is refused with
//! [`EmitError::Unsupported`] rather than emitted into yaml that would
//! parse back to something different — the same discipline
//! `smix-recorder`'s `generate_maestro_yaml` uses.

mod stays;
mod steps;
use steps::*;

use crate::Step;
use serde_norway::{Mapping, Number, Value};
use smix_selector::{Modifiers, Pattern, Selector};

/// Why a `Vec<Step>` could not be emitted to faithful maestro yaml.
#[derive(Debug, thiserror::Error)]
pub enum EmitError {
    /// A step variant, or a selector form it carries, has no maestro yaml
    /// spelling that parses back to the same value. `verb` names the
    /// offending step or selector form.
    #[error("cannot emit `{verb}` as maestro yaml that round-trips faithfully")]
    Unsupported {
        /// The step verb or selector form that could not be emitted.
        verb: &'static str,
    },
    /// The yaml serializer failed on the assembled AST.
    #[error("yaml serialize failed: {0}")]
    Serialize(String),
}

/// Emit a maestro yaml flow that [`crate::parse_flow_yaml`] parses back
/// into the same `steps`. `app_id` becomes the `appId:` header.
///
/// # Errors
///
/// [`EmitError::Unsupported`] when a step (or a selector it carries) is
/// outside the round-trip core set; [`EmitError::Serialize`] on a yaml
/// writer failure.
pub fn emit_flow_yaml(steps: &[Step], app_id: &str) -> Result<String, EmitError> {
    let mut body: Vec<Value> = Vec::with_capacity(steps.len());
    for step in steps {
        body.push(emit_step(step)?);
    }

    let mut header = Mapping::new();
    header.insert(
        Value::String("appId".to_string()),
        Value::String(app_id.to_string()),
    );
    let header_str = serde_norway::to_string(&Value::Mapping(header))
        .map_err(|e| EmitError::Serialize(e.to_string()))?;
    let header_str = header_str.trim_end();
    let body_str =
        serde_norway::to_string(&body).map_err(|e| EmitError::Serialize(e.to_string()))?;
    let body_str = body_str.trim_end();

    Ok(format!("{header_str}\n---\n{body_str}\n"))
}

fn emit_step(step: &Step) -> Result<Value, EmitError> {
    match step {
        Step::TapOn { .. }
        | Step::Swipe { .. }
        | Step::ScrollUntilVisible { .. }
        | Step::Scroll => emit_touch_step(step),
        Step::InputText(..)
        | Step::InputTextInto { .. }
        | Step::SetText { .. }
        | Step::Back(..)
        | Step::PressKey(..)
        | Step::PressKeyCombo(..)
        | Step::EraseText(..)
        | Step::HideKeyboard => emit_input_step(step),
        Step::AssertVisible { .. }
        | Step::RememberBounds { .. }
        | Step::NeverVisible { .. }
        | Step::Stays { .. }
        | Step::ExtendedWaitUntilShown { .. }
        | Step::AssertBoundsUnchanged { .. }
        | Step::AssertVideo { .. }
        | Step::AssertNotVisible { .. }
        | Step::ExtendedWaitUntil { .. }
        | Step::WaitForAnimationToEnd { .. } => emit_assert_step(step),
        Step::StopApp | Step::LaunchApp { .. } | Step::Optional(..) => emit_app_step(step),
        other => Err(EmitError::Unsupported {
            verb: step_verb(other),
        }),
    }
}

/// A selector as a mapping, so a verb's own keys can ride beside it.
/// The bare-string form (`"Save"`) is `text:` spelled short.
fn selector_mapping(selector: &Selector) -> Result<Mapping, EmitError> {
    match selector_to_maestro(selector)? {
        Value::Mapping(m) => Ok(m),
        Value::String(s) => {
            let mut m = Mapping::new();
            m.insert(Value::String("text".into()), Value::String(s));
            Ok(m)
        }
        _ => Err(EmitError::Unsupported {
            verb: "rememberBounds",
        }),
    }
}

fn single(verb: &str, value: Value) -> Value {
    let mut m = Mapping::new();
    m.insert(Value::String(verb.into()), value);
    Value::Mapping(m)
}

fn xy(p: (f64, f64)) -> Value {
    let mut m = Mapping::new();
    m.insert(Value::String("x".into()), Value::Number(Number::from(p.0)));
    m.insert(Value::String("y".into()), Value::Number(Number::from(p.1)));
    Value::Mapping(m)
}

fn permission_action(action: crate::MaestroPermissionAction) -> &'static str {
    match action {
        crate::MaestroPermissionAction::Allow => "allow",
        crate::MaestroPermissionAction::Deny => "deny",
        crate::MaestroPermissionAction::Unset => "unset",
    }
}

fn is_default_modifiers(m: &Modifiers) -> bool {
    m.is_empty()
}

/// Selector → maestro yaml node the parser's selector arms read back.
/// Only the base forms with no modifiers and no lossy pattern survive a
/// faithful round-trip: `id` / `label` maps, and a bare literal text
/// string. A regex pattern (or a literal carrying `|`, which the parser
/// re-reads as a regex), any modifier, or any richer selector form is
/// refused.
fn selector_to_maestro(selector: &Selector) -> Result<Value, EmitError> {
    match selector {
        Selector::Id { id, modifiers } if is_default_modifiers(modifiers) => {
            let mut m = Mapping::new();
            m.insert(Value::String("id".into()), Value::String(id.clone()));
            Ok(Value::Mapping(m))
        }
        Selector::Label { label, modifiers } if is_default_modifiers(modifiers) => {
            let mut m = Mapping::new();
            m.insert(Value::String("label".into()), Value::String(label.clone()));
            Ok(Value::Mapping(m))
        }
        Selector::Text { text, modifiers } if is_default_modifiers(modifiers) => match text {
            Pattern::Text(s) if !s.contains('|') => Ok(Value::String(s.clone())),
            Pattern::Text(_) => Err(EmitError::Unsupported { verb: "text|regex" }),
            Pattern::Regex { .. } => Err(EmitError::Unsupported { verb: "text-regex" }),
        },
        Selector::Id { .. } | Selector::Label { .. } | Selector::Text { .. } => {
            Err(EmitError::Unsupported {
                verb: "selector-modifiers",
            })
        }
        Selector::Role { .. } => Err(EmitError::Unsupported { verb: "role" }),
        Selector::Focused { .. } => Err(EmitError::Unsupported { verb: "focused" }),
        Selector::Anchor { .. } => Err(EmitError::Unsupported { verb: "anchor" }),
        Selector::LocalizedText { .. } => Err(EmitError::Unsupported {
            verb: "localizedText",
        }),
        Selector::OcrText { .. } => Err(EmitError::Unsupported { verb: "ocrText" }),
        Selector::AnchorRelative { .. } => Err(EmitError::Unsupported {
            verb: "anchorRelative",
        }),
        Selector::Point { .. } => Err(EmitError::Unsupported { verb: "point" }),
        Selector::Fallback { .. } => Err(EmitError::Unsupported { verb: "fallback" }),
    }
}

fn step_verb(step: &Step) -> &'static str {
    match step {
        Step::UntilEffect { action, .. } | Step::Optional(action) => step_verb(action),
        Step::TapOn { .. } => "tapOn",
        Step::TapAtPoint { .. } => "tapAtPoint",
        Step::WebViewEval { .. } => "webViewEval",
        Step::WaitForAnimationToEnd { .. } => "waitForAnimationToEnd",
        Step::SwipeOver { .. } => "swipe",
        Step::Pinch { .. } => "pinch",
        Step::Drag { .. } => "drag",
        Step::HoverOn { .. } => "hoverOn",
        Step::HoverAway => "hoverAway",
        Step::RightClickOn { .. } => "rightClickOn",
        Step::MouseWheel { .. } => "mouseWheel",
        Step::MouseDrag { .. } => "mouseDrag",
        Step::SetWindowSize { .. } => "setWindowSize",
        Step::ExtendedWaitUntil { .. } => "extendedWaitUntil",
        Step::AssertVisible { .. } => "assertVisible",
        Step::InputText(_) | Step::InputSecret { .. } => "inputText",
        Step::InputTextInto { .. } => "inputTextInto",
        Step::SetText { .. } => "inputText",
        Step::PressKey(_) | Step::PressKeyCombo(_) => "pressKey",
        Step::Back(_) => "back",
        Step::RunFlow(_) => "runFlow",
        Step::RunFlowConditional { .. } => "runFlowConditional",
        Step::RunFlowInline { .. } => "runFlowInline",
        Step::ScrollUntilVisible { .. } => "scrollUntilVisible",
        Step::EraseText(_) => "eraseText",
        Step::Swipe { .. } => "swipe",
        Step::LaunchApp { .. } => "launchApp",
        Step::ClearAppData { .. } => "clearAppData",
        Step::ResetAppData { .. } => "resetAppData",
        Step::ClearUserDefaults { .. } => "clearUserDefaults",
        Step::OpenLink(_) => "openLink",
        Step::SendPush(_) => "sendPush",
        Step::StopApp => "stopApp",
        Step::Scroll => "scroll",
        Step::HideKeyboard => "hideKeyboard",
        Step::AssertNotVisible { .. } => "assertNotVisible",
        Step::KillApp { .. } => "killApp",
        Step::ClearState { .. } => "clearState",
        Step::ClearKeychain => "clearKeychain",
        Step::TakeScreenshot { .. } => "takeScreenshot",
        Step::SetClipboard(_) => "setClipboard",
        Step::PasteText { .. } => "pasteText",
        Step::CopyTextFrom { .. } => "copyTextFrom",
        Step::RememberBounds { .. } => "rememberBounds",
        Step::AssertBoundsUnchanged { .. } => "assertBoundsUnchanged",
        Step::AssertVideo { playing, .. } => video_verb(*playing),
        Step::NeverVisible { .. } => "neverVisible",
        Step::Stays { .. } => "stays",
        Step::ExtendedWaitUntilShown { .. } => "extendedWaitUntil",
        Step::DoubleTapOn { .. } => "doubleTapOn",
        Step::RepeatTap { .. } => "repeatTap",
        Step::LongPressOn { .. } => "longPressOn",
        Step::AssertTrue { .. } => "assertTrue",
        Step::Repeat { .. } => "repeat",
        Step::Retry { .. } => "retry",
        Step::RunScript { .. } => "runScript",
        Step::EvalScript { .. } => "evalScript",
        Step::SetLocation { .. } => "setLocation",
        Step::ClearLocation => "clearLocation",
        Step::Travel { .. } => "travel",
        Step::SetPermissions { .. } => "setPermissions",
        Step::AddMedia { .. } => "addMedia",
        Step::SetOrientation { .. } => "setOrientation",
        Step::SetPosture { .. } => "setPosture",
        Step::RotateCrown { .. } => "rotateCrown",
        Step::SetEnvironment { .. } => "setEnvironment",
        Step::StartRecording { .. } => "startRecording",
        Step::StopRecording => "stopRecording",
        Step::AssertScreenshot { .. } => "assertScreenshot",
        Step::AssertCondition { .. } => "assertCondition",
        Step::ExtractWithAI { .. } => "extractWithAI",
        Step::ExpectSignal { .. } => "expectSignal",
        Step::ExpectSignals { .. } => "expectSignals",
        Step::ExpectLogClean => "expectLogClean",
        Step::Fixture { .. } => "fixture",
    }
}

fn video_verb(playing: bool) -> &'static str {
    if playing {
        "assertVideoPlaying"
    } else {
        "assertVideoFrozen"
    }
}
