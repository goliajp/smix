//! Classes drawn over `Step` and `Selector`, one arm per variant, so a new
//! variant is a compile error here instead of landing on `false` unasked.

use crate::runtime::*;

/// Steps whose failure comes from a nested `run_steps`, already
/// carrying the inner step's number.
pub(crate) fn recurses_into_steps(step: &Step) -> bool {
    match step {
        Step::RunFlow(..) | Step::RunFlowConditional { .. } | Step::RunFlowInline { .. } => true,
        Step::TapOn { .. }
        | Step::UntilEffect { .. }
        | Step::TapAtPoint { .. }
        | Step::WebViewEval { .. }
        | Step::WaitForAnimationToEnd { .. }
        | Step::ExtendedWaitUntil { .. }
        | Step::AssertVisible { .. }
        | Step::Optional(..)
        | Step::InputText(..)
        | Step::InputTextInto { .. }
        | Step::SetText { .. }
        | Step::InputSecret { .. }
        | Step::PressKey(..)
        | Step::PressKeyCombo(..)
        | Step::Back(..)
        | Step::ScrollUntilVisible { .. }
        | Step::EraseText(..)
        | Step::Swipe { .. }
        | Step::SwipeOver { .. }
        | Step::Pinch { .. }
        | Step::HoverOn { .. }
        | Step::HoverAway
        | Step::RightClickOn { .. }
        | Step::MouseWheel { .. }
        | Step::MouseDrag { .. }
        | Step::SetWindowSize { .. }
        | Step::Drag { .. }
        | Step::LaunchApp { .. }
        | Step::ClearAppData { .. }
        | Step::ResetAppData { .. }
        | Step::ClearUserDefaults { .. }
        | Step::OpenLink(..)
        | Step::SendPush(..)
        | Step::StopApp
        | Step::Scroll
        | Step::HideKeyboard
        | Step::AssertNotVisible { .. }
        | Step::KillApp { .. }
        | Step::ClearState { .. }
        | Step::ClearKeychain
        | Step::TakeScreenshot { .. }
        | Step::SetClipboard(..)
        | Step::PasteText { .. }
        | Step::CopyTextFrom { .. }
        | Step::DoubleTapOn { .. }
        | Step::RepeatTap { .. }
        | Step::LongPressOn { .. }
        | Step::AssertTrue { .. }
        | Step::Repeat { .. }
        | Step::Retry { .. }
        | Step::RunScript { .. }
        | Step::EvalScript { .. }
        | Step::SetLocation { .. }
        | Step::ClearLocation
        | Step::Travel { .. }
        | Step::SetPermissions { .. }
        | Step::AddMedia { .. }
        | Step::SetOrientation { .. }
        | Step::SetPosture { .. }
        | Step::RotateCrown { .. }
        | Step::SetEnvironment { .. }
        | Step::AssertVideo { .. }
        | Step::StartRecording { .. }
        | Step::StopRecording
        | Step::AssertScreenshot { .. }
        | Step::RememberBounds { .. }
        | Step::AssertBoundsUnchanged { .. }
        | Step::NeverVisible { .. }
        | Step::Stays { .. }
        | Step::ExtendedWaitUntilShown { .. }
        | Step::AssertCondition { .. }
        | Step::ExtractWithAI { .. }
        | Step::ExpectSignal { .. }
        | Step::ExpectSignals { .. }
        | Step::ExpectLogClean
        | Step::Fixture { .. } => false,
    }
}

/// Selectors that name a point the tree cannot read: the point itself,
/// words found by OCR, or an anchor plus a shift.
pub(crate) fn names_a_point_off_the_tree(sel: &Selector) -> bool {
    match sel {
        Selector::OcrText { .. } | Selector::AnchorRelative { .. } | Selector::Point { .. } => true,
        Selector::Text { .. }
        | Selector::Id { .. }
        | Selector::Label { .. }
        | Selector::Role { .. }
        | Selector::Focused { .. }
        | Selector::Anchor { .. }
        | Selector::LocalizedText { .. }
        | Selector::Fallback { .. } => false,
    }
}
