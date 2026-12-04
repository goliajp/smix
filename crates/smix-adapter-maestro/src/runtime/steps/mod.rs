//! One step: refuse what the verb cannot read, then hand it to its family.

use crate::runtime::*;

mod app;
mod assert;
mod control;
mod device;
mod input;
mod media;
mod signals;
mod tap;
mod touch;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    pub(crate) async fn run_step(
        &mut self,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        refuse_what_this_verb_cannot_read(step)?;
        match step {
            Step::TapOn { .. }
            | Step::TapAtPoint { .. }
            | Step::DoubleTapOn { .. }
            | Step::RepeatTap { .. }
            | Step::LongPressOn { .. } => self.run_tap_step(step, warnings).await,
            Step::ScrollUntilVisible { .. }
            | Step::Swipe { .. }
            | Step::SwipeOver { .. }
            | Step::Pinch { .. }
            | Step::Drag { .. }
            | Step::HoverOn { .. }
            | Step::HoverAway
            | Step::RightClickOn { .. }
            | Step::MouseWheel { .. }
            | Step::MouseDrag { .. }
            | Step::Scroll => self.run_gesture_step(step).await,
            Step::InputSecret { .. }
            | Step::InputText(..)
            | Step::InputTextInto { .. }
            | Step::SetText { .. }
            | Step::Back(..)
            | Step::PressKeyCombo(..)
            | Step::PressKey(..)
            | Step::EraseText(..)
            | Step::HideKeyboard
            | Step::SetClipboard(..)
            | Step::PasteText { .. }
            | Step::CopyTextFrom { .. } => self.run_input_step(step).await,
            Step::WaitForAnimationToEnd { .. }
            | Step::ExtendedWaitUntil { .. }
            | Step::AssertVisible { .. }
            | Step::AssertNotVisible { .. }
            | Step::NeverVisible { .. }
            | Step::Stays { .. }
            | Step::ExtendedWaitUntilShown { .. }
            | Step::RememberBounds { .. }
            | Step::AssertBoundsUnchanged { .. } => self.run_wait_step(step, warnings).await,
            Step::WebViewEval { .. }
            | Step::AssertTrue { .. }
            | Step::AssertCondition { .. }
            | Step::ExtractWithAI { .. }
            | Step::ExpectSignal { .. }
            | Step::ExpectSignals { .. }
            | Step::ExpectLogClean => self.run_check_step(step, warnings).await,
            Step::KillApp { .. }
            | Step::LaunchApp { .. }
            | Step::OpenLink(..)
            | Step::SendPush(..)
            | Step::StopApp => self.run_lifecycle_step(step, warnings).await,
            Step::ClearAppData { .. }
            | Step::ClearUserDefaults { .. }
            | Step::ResetAppData { .. }
            | Step::ClearState { .. }
            | Step::ClearKeychain
            | Step::SetPermissions { .. } => self.run_app_data_step(step, warnings).await,
            Step::SetWindowSize { .. }
            | Step::SetLocation { .. }
            | Step::ClearLocation
            | Step::Travel { .. }
            | Step::AddMedia { .. }
            | Step::SetOrientation { .. }
            | Step::SetEnvironment { .. }
            | Step::SetPosture { .. }
            | Step::RotateCrown { .. } => self.run_device_step(step).await,
            Step::Optional(..)
            | Step::UntilEffect { .. }
            | Step::Repeat { .. }
            | Step::Retry { .. }
            | Step::RunScript { .. }
            | Step::EvalScript { .. }
            | Step::Fixture { .. }
            | Step::RunFlow(..)
            | Step::RunFlowInline { .. }
            | Step::RunFlowConditional { .. } => self.run_control_step(step, warnings).await,
            Step::TakeScreenshot { .. }
            | Step::AssertVideo { .. }
            | Step::StartRecording { .. }
            | Step::StopRecording
            | Step::AssertScreenshot { .. } => self.run_media_step(step, warnings).await,
        }
    }

    /// What `runScript` does: say plainly that it cannot.
    ///
    /// maestro runs these on GraalJS and smix has no JS runtime, so the
    /// verb parses — a flow stays portable — and fails loudly rather
    /// than passing over a step that did nothing.
    pub(crate) fn run_script_unsupported(source: &str) -> Result<RunStepReport, RunError> {
        Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: format!(
                "runScript: a complete JS runtime is not supported (maestro runs these on GraalJS). Move scripting logic out of yaml, or use assertTrue with the minimal expression engine (== != && || ! () output.x .contains()). source snippet: {:?}",
                source.chars().take(80).collect::<String>()
            ),
            suggestions: vec![
                "Replace inline JS with assertTrue + minimal expression engine".to_string(),
                "Or wait for v6+ when full JS runtime ships".to_string(),
            ],
            ..Default::default()
        })))
    }
}
