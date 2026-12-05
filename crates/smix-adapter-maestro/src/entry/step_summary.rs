use crate::Step;

mod app_device;
use app_device::*;
mod on_screen;
use on_screen::*;

/// A step's one-line description, richer than its verb; `run_steps` writes
/// it as each step starts, the debug record keys off the bare verb.
pub(crate) fn summarize_step(step: &Step) -> String {
    match step {
        Step::RepeatTap { .. }
        | Step::Drag { .. }
        | Step::Pinch { .. }
        | Step::SwipeOver { .. }
        | Step::TapOn { .. }
        | Step::TapAtPoint { .. }
        | Step::ScrollUntilVisible { .. }
        | Step::Swipe { .. }
        | Step::Scroll
        | Step::HoverOn { .. }
        | Step::HoverAway
        | Step::RightClickOn { .. }
        | Step::MouseWheel { .. }
        | Step::MouseDrag { .. }
        | Step::DoubleTapOn { .. }
        | Step::LongPressOn { .. }
        | Step::InputText(..)
        | Step::InputSecret { .. }
        | Step::InputTextInto { .. }
        | Step::SetText { .. }
        | Step::PressKey(..)
        | Step::PressKeyCombo(..)
        | Step::EraseText(..)
        | Step::HideKeyboard
        | Step::Back(..)
        | Step::SetClipboard(..)
        | Step::PasteText { .. }
        | Step::CopyTextFrom { .. }
        | Step::WebViewEval { .. }
        | Step::WaitForAnimationToEnd { .. }
        | Step::ExtendedWaitUntil { .. }
        | Step::AssertVisible { .. }
        | Step::AssertCondition { .. }
        | Step::ExtractWithAI { .. }
        | Step::AssertNotVisible { .. }
        | Step::RememberBounds { .. }
        | Step::AssertBoundsUnchanged { .. }
        | Step::NeverVisible { .. }
        | Step::Stays { .. }
        | Step::ExtendedWaitUntilShown { .. }
        | Step::AssertTrue { .. }
        | Step::ExpectSignal { .. }
        | Step::ExpectSignals { .. }
        | Step::ExpectLogClean => summarize_on_screen_step(step),
        Step::LaunchApp { .. }
        | Step::OpenLink(..)
        | Step::SendPush(..)
        | Step::StopApp
        | Step::ClearAppData { .. }
        | Step::ResetAppData { .. }
        | Step::ClearUserDefaults { .. }
        | Step::KillApp { .. }
        | Step::ClearState { .. }
        | Step::ClearKeychain
        | Step::SetPermissions { .. }
        | Step::SetWindowSize { .. }
        | Step::SetLocation { .. }
        | Step::ClearLocation
        | Step::Travel { .. }
        | Step::AddMedia { .. }
        | Step::SetOrientation { .. }
        | Step::SetPosture { .. }
        | Step::SetEnvironment { .. }
        | Step::RotateCrown { .. }
        | Step::Optional(..)
        | Step::UntilEffect { .. }
        | Step::RunFlow(..)
        | Step::RunFlowConditional { .. }
        | Step::RunFlowInline { .. }
        | Step::Repeat { .. }
        | Step::Retry { .. }
        | Step::RunScript { .. }
        | Step::EvalScript { .. }
        | Step::Fixture { .. }
        | Step::TakeScreenshot { .. }
        | Step::AssertVideo { .. }
        | Step::StartRecording { .. }
        | Step::StopRecording
        | Step::AssertScreenshot { .. } => summarize_app_device_step(step),
    }
}

/// ` "label"` for a labelled block — maestro reports a labelled command
/// by its label.
fn block_label(opts: &crate::BlockOptions) -> String {
    opts.label
        .as_ref()
        .map(|l| format!(" \"{l}\""))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The step line is where a fixture's own timeout shows: the registry
    /// declares one, and a yaml override that is not printed cannot be told
    /// apart from the registry's when the step runs out of time.
    #[test]
    fn a_fixture_step_names_its_timeout_override() {
        let with = Step::Fixture {
            id: "seed-user".into(),
            timeout_ms: Some(1500),
        };
        let without = Step::Fixture {
            id: "seed-user".into(),
            timeout_ms: None,
        };
        assert_eq!(summarize_step(&with), "fixture seed-user (timeoutMs=1500)");
        assert_eq!(summarize_step(&without), "fixture seed-user");
    }
}
