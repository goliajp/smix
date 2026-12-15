//! Which steps of a flow a physical device must be opted in to, read from
//! the files before anything is started.
//!
//! What a flow decides while it runs is not here: a step under a condition
//! that looks at the screen or at a variable is refused when it is reached.

use std::path::{Path, PathBuf};

use smix_driver::Platform;
use smix_sdk::consent::{self, Consent};
use smix_simctl::DeviceControlError;

use crate::runtime::{resolve_std_subflow, script_condition_holds, summarize_step_verb};
use crate::{FlowCondition, FlowPlatform, Step, parse_flow_file, parse_flow_yaml};

/// A step that needs the opt-in, as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Needs {
    file: PathBuf,
    /// Its place in that file, counted from 1; a step inside a block has
    /// its place in the block after the block's own.
    step: String,
    said: String,
}

impl std::fmt::Display for Needs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { file, step, said } = self;
        write!(f, "{} step {step}: {said}", file.display())
    }
}

/// Refuse `flows` on `phone`, a physical device, when it was not opted in
/// and a step that needs it will run whatever the screen shows. Every such
/// step is named, and nothing is sent to the device. The caller decides
/// whether its device is a phone; `None` is a device that is not one, or
/// none at all.
///
/// A flow that does not parse is passed over: its own run says why.
///
/// # Errors
///
/// [`DeviceControlError::OptInMissing`], and
/// [`DeviceControlError::OptInUnread`] when the registry could not be read.
pub fn refuse_without_opt_in(
    flows: &[PathBuf],
    platform: FlowPlatform,
    phone: Option<&str>,
) -> Result<(), DeviceControlError> {
    let Some(phone) = phone else {
        return Ok(());
    };
    refuse_for(phone, &needed(flows, platform))
}

/// The steps of `flows` that need a phone's opt-in, in order.
pub(crate) fn needed(flows: &[PathBuf], platform: FlowPlatform) -> Vec<Needs> {
    flows
        .iter()
        .flat_map(|flow| needed_by(flow, platform.to_driver()))
        .collect()
}

/// [`refuse_without_opt_in`] for steps already found.
pub(crate) fn refuse_for(phone: &str, needs: &[Needs]) -> Result<(), DeviceControlError> {
    judge(phone, needs, consent::recorded)
}

fn judge(
    device: &str,
    needs: &[Needs],
    read: impl Fn(&str) -> Consent,
) -> Result<(), DeviceControlError> {
    if needs.is_empty() {
        return Ok(());
    }
    let steps: Vec<String> = needs.iter().map(|n| format!("  {n}")).collect();
    let action = format!("the run, which has\n{}", steps.join("\n"));
    consent::answer(device, &action, read(device))
}

fn needed_by(flow: &Path, platform: Platform) -> Vec<Needs> {
    let mut walk = Walk {
        platform,
        open: Vec::new(),
        found: Vec::new(),
    };
    if parse_flow_file(flow).is_ok() {
        walk.file(flow);
    }
    walk.found
}

struct Walk {
    platform: Platform,
    /// The files being read, so a flow that runs itself ends.
    open: Vec<PathBuf>,
    found: Vec<Needs>,
}

impl Walk {
    fn file(&mut self, path: &Path) {
        let Ok(whole) = path.canonicalize() else {
            return;
        };
        if self.open.contains(&whole) {
            return;
        }
        let Some(flow) = std::fs::read_to_string(&whole)
            .ok()
            .and_then(|yaml| parse_flow_yaml(&yaml).ok())
        else {
            return;
        };
        self.open.push(whole);
        self.steps(path, "", &flow.steps);
        self.open.pop();
    }

    fn steps(&mut self, file: &Path, within: &str, steps: &[Step]) {
        for (i, step) in steps.iter().enumerate() {
            self.step(file, &format!("{within}{}", i + 1), step);
        }
    }

    fn subflow(&mut self, file: &Path, rel: &str) {
        let dir = file.parent().unwrap_or(Path::new("."));
        let beside = dir.join(rel);
        let shipped = || resolve_std_subflow(rel.strip_prefix("std/")?, dir);
        match beside.exists() {
            true => self.file(&beside),
            false => shipped().iter().for_each(|f| self.file(f)),
        }
    }

    fn step(&mut self, file: &Path, at: &str, step: &Step) {
        let within = format!("{at}.");
        let said = match step {
            Step::RunFlow(rel) => return self.subflow(file, rel),
            Step::RunFlowConditional(a) => {
                if self.will_run(a.when.as_ref()) {
                    self.subflow(file, &a.file);
                }
                return;
            }
            Step::RunFlowInline(a) => {
                if self.will_run(a.when.as_ref()) {
                    self.steps(file, &within, &a.steps);
                }
                return;
            }
            Step::Repeat(a) => {
                let asks_first = a.while_expr.is_some() || !self.will_run(a.while_.as_deref());
                if !asks_first && a.times != Some(0) {
                    self.steps(file, &within, &a.commands);
                }
                return;
            }
            Step::Retry(a) => return self.steps(file, &within, &a.commands),
            // optional skips what was looked for and not there; a refusal
            // fails the step with it or without
            Step::Optional(inner) => return self.step(file, at, inner),
            Step::UntilEffect(a) => return self.step(file, at, &a.action),
            // without stopping the app the wipe is ignored, with a warning
            Step::LaunchApp(a) if a.stop_app && (a.clear_state || a.clear_keychain) => {
                let named = [
                    (a.clear_state, "clearState"),
                    (a.clear_keychain, "clearKeychain"),
                ];
                let named: Vec<&str> = named
                    .iter()
                    .filter(|(on, _)| *on)
                    .map(|(_, n)| *n)
                    .collect();
                format!("launchApp with {}", named.join(" and "))
            }
            // its text goes through the clipboard
            Step::PasteText(a) if a.text.is_some() => "pasteText with a text".to_string(),
            Step::ClearAppData(..)
            | Step::ResetAppData(..)
            | Step::ClearUserDefaults(..)
            | Step::ClearState(..)
            | Step::ClearKeychain
            | Step::SetClipboard(..)
            | Step::CopyTextFrom(..)
            | Step::SetLocation(..)
            | Step::ClearLocation
            | Step::Travel(..)
            | Step::AddMedia(..) => summarize_step_verb(step),
            Step::LaunchApp(..)
            | Step::PasteText(..)
            | Step::TapOn(..)
            | Step::TapAtPoint(..)
            | Step::WebViewEval(..)
            | Step::WaitForAnimationToEnd(..)
            | Step::ExtendedWaitUntil(..)
            | Step::AssertVisible(..)
            | Step::InputText(..)
            | Step::InputTextInto(..)
            | Step::SetText(..)
            | Step::InputSecret(..)
            | Step::PressKey(..)
            | Step::PressKeyCombo(..)
            | Step::Back(..)
            | Step::ScrollUntilVisible(..)
            | Step::EraseText(..)
            | Step::Swipe(..)
            | Step::SwipeOver(..)
            | Step::Pinch(..)
            | Step::HoverOn(..)
            | Step::HoverAway
            | Step::RightClickOn(..)
            | Step::MouseWheel(..)
            | Step::MouseDrag(..)
            | Step::SetWindowSize(..)
            | Step::Drag(..)
            | Step::OpenLink(..)
            | Step::SendPush(..)
            | Step::StopApp
            | Step::Scroll
            | Step::HideKeyboard
            | Step::AssertNotVisible(..)
            | Step::KillApp(..)
            | Step::TakeScreenshot(..)
            | Step::DoubleTapOn(..)
            | Step::RepeatTap(..)
            | Step::LongPressOn(..)
            | Step::AssertTrue(..)
            | Step::RunScript(..)
            | Step::EvalScript(..)
            | Step::SetPermissions(..)
            | Step::SetOrientation(..)
            | Step::SetPosture(..)
            | Step::RotateCrown(..)
            | Step::SetEnvironment(..)
            | Step::AssertVideo(..)
            | Step::StartRecording(..)
            | Step::StopRecording
            | Step::AssertScreenshot(..)
            | Step::RememberBounds(..)
            | Step::AssertBoundsUnchanged(..)
            | Step::NeverVisible(..)
            | Step::Stays(..)
            | Step::ExtendedWaitUntilShown(..)
            | Step::AssertCondition(..)
            | Step::ExtractWithAI(..)
            | Step::ExpectSignal(..)
            | Step::ExpectSignals(..)
            | Step::ExpectLogClean
            | Step::Fixture(..) => return,
        };
        self.found.push(Needs {
            file: file.to_path_buf(),
            step: at.to_string(),
            said,
        });
    }

    /// Whether a block under `when` runs whatever the device shows. False
    /// for one that does not run, and for one only the run can decide.
    fn will_run(&self, when: Option<&FlowCondition>) -> bool {
        let Some(when) = when else {
            return true;
        };
        when.platform.is_none_or(|p| p.matches(self.platform))
            && when.visible.is_none()
            && when.not_visible.is_none()
            && when
                .script
                .as_deref()
                .is_none_or(|s| !s.contains("${") && script_condition_holds(s))
    }
}

#[cfg(test)]
mod tests;
