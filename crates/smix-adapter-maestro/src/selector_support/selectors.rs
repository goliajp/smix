use super::*;

/// Each selector this step carries, with the slot it sits in.
///
/// Exhaustive over `Step` for the same reason `slots` is: a variant
/// that carries a selector and says nothing here would be checked by
/// nothing.
#[must_use]
pub fn slot_selectors(step: &Step) -> Vec<(Slot, &Selector)> {
    match step {
        Step::Optional(inner) => slot_selectors(inner),
        Step::UntilEffect(crate::UntilEffectArgs {
            action,
            until,
            until_visible,
            ..
        }) => {
            let mut v = slot_selectors(action);
            let slot = if *until_visible {
                Slot::WaitVisibleTarget
            } else {
                Slot::WaitNotVisibleTarget
            };
            v.push((slot, until));
            v
        }
        Step::TapOn(crate::TapOnArgs { selector, .. }) => vec![(Slot::TapOnTarget, selector)],
        Step::SwipeOver(crate::SwipeOverArgs { selector, .. }) => {
            vec![(Slot::SwipeOverTarget, selector)]
        }
        Step::Drag(crate::DragArgs { from, to, .. }) => {
            vec![(Slot::DragEnd, from), (Slot::DragEnd, to)]
        }
        Step::Pinch(crate::PinchArgs {
            at: crate::PinchAt::Over(selector),
            ..
        }) => vec![(Slot::PinchTarget, selector)],
        Step::HoverOn(crate::HoverOnArgs { selector }) => vec![(Slot::HoverTarget, selector)],
        Step::RightClickOn(crate::RightClickOnArgs { selector })
        | Step::MouseWheel(crate::MouseWheelArgs { selector, .. }) => {
            vec![(Slot::MouseTarget, selector)]
        }
        Step::MouseDrag(crate::MouseDragArgs { from, to }) => {
            let mut v = vec![(Slot::MouseTarget, from)];
            if let crate::MouseDragTo::Element(sel) = to {
                v.push((Slot::MouseTarget, sel));
            }
            v
        }
        Step::RepeatTap(crate::RepeatTapArgs { selector, .. }) => {
            vec![(Slot::RepeatTapTarget, selector)]
        }
        Step::DoubleTapOn(crate::DoubleTapOnArgs { selector, .. }) => {
            vec![(Slot::DoubleTapTarget, selector)]
        }
        Step::LongPressOn(crate::LongPressOnArgs { selector, .. }) => {
            vec![(Slot::LongPressTarget, selector)]
        }
        Step::InputTextInto(crate::InputTextIntoArgs { selector, .. }) => {
            vec![(Slot::FillTarget, selector)]
        }
        Step::SetText(crate::SetTextArgs { selector, .. })
        | Step::InputSecret(crate::InputSecretArgs { selector, .. }) => selector
            .iter()
            .map(|selector| (Slot::FillTarget, selector))
            .collect(),
        Step::CopyTextFrom(crate::CopyTextFromArgs { selector, .. }) => {
            vec![(Slot::CopyTextSource, selector)]
        }
        Step::RememberBounds(crate::RememberBoundsArgs { selector, .. })
        | Step::AssertBoundsUnchanged(crate::AssertBoundsUnchangedArgs { selector, .. })
        | Step::AssertVideo(crate::AssertVideoArgs { selector, .. }) => {
            vec![(Slot::BoundsTarget, selector)]
        }
        Step::AssertVisible(crate::AssertVisibleArgs { selector, .. }) => {
            vec![(Slot::AssertVisibleTarget, selector)]
        }
        Step::NeverVisible(crate::NeverVisibleArgs { selector, .. }) => {
            vec![(Slot::NeverVisibleTarget, selector)]
        }
        // the inner steps' selectors are checked as each of them runs
        Step::Stays(crate::StaysArgs { condition, .. }) => vec![(
            match condition {
                crate::Condition::Visible(_) => Slot::StaysVisibleTarget,
                crate::Condition::NotVisible(_) => Slot::StaysNotVisibleTarget,
                crate::Condition::Shown(_) => Slot::ShownTarget,
            },
            condition.selector(),
        )],
        Step::ExtendedWaitUntilShown(crate::ExtendedWaitUntilShownArgs { shown, .. }) => {
            vec![(Slot::ShownTarget, &shown.selector)]
        }
        Step::AssertNotVisible(crate::AssertNotVisibleArgs { selector, .. }) => {
            vec![(Slot::AssertNotVisibleTarget, selector)]
        }
        Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
            selector,
            expect_visible,
            ..
        }) => vec![(
            if *expect_visible {
                Slot::WaitVisibleTarget
            } else {
                Slot::WaitNotVisibleTarget
            },
            selector,
        )],
        Step::ScrollUntilVisible(crate::ScrollUntilVisibleArgs { selector, .. }) => {
            vec![(Slot::ScrollTarget, selector)]
        }
        Step::RunFlowInline(crate::RunFlowInlineArgs { when, .. })
        | Step::RunFlowConditional(crate::RunFlowConditionalArgs { when, .. }) => when
            .iter()
            .flat_map(|c| c.visible.iter().chain(c.not_visible.iter()))
            .map(|s| (Slot::RunFlowGate, s))
            .collect(),
        Step::TakeScreenshot(crate::TakeScreenshotArgs { annotations, .. }) => annotations
            .iter()
            .flat_map(annotation_positions)
            .filter_map(|pos| match pos {
                AnnotationPos::Selector(sel) => Some((Slot::AnnotationAnchor, sel)),
                AnnotationPos::Pixel { .. } | AnnotationPos::Normalized { .. } => None,
            })
            .collect(),
        Step::TapAtPoint(..)
        | Step::HoverAway
        | Step::SetWindowSize(..)
        | Step::WebViewEval(..)
        | Step::WaitForAnimationToEnd(..)
        | Step::InputText { .. }
        | Step::PressKey { .. }
        | Step::PressKeyCombo(_)
        | Step::Back(_)
        | Step::RunFlow { .. }
        | Step::EraseText { .. }
        | Step::Swipe(..)
        | Step::LaunchApp(..)
        | Step::ClearAppData(..)
        | Step::ResetAppData(..)
        | Step::ClearUserDefaults(..)
        | Step::OpenLink { .. }
        | Step::SendPush(_)
        | Step::StopApp
        | Step::Scroll
        | Step::HideKeyboard
        | Step::KillApp(..)
        | Step::ClearState(..)
        | Step::ClearKeychain
        | Step::SetClipboard { .. }
        | Step::PasteText(..)
        | Step::AssertTrue(..)
        | Step::Repeat(..)
        | Step::Retry(..)
        | Step::RunScript(..)
        | Step::EvalScript(..)
        | Step::SetLocation(..)
        | Step::ClearLocation
        | Step::Travel(..)
        | Step::SetPermissions(..)
        | Step::AddMedia(..)
        | Step::SetOrientation(..)
        | Step::SetPosture(..)
        | Step::SetEnvironment(..)
        | Step::RotateCrown(..)
        | Step::StartRecording(..)
        | Step::StopRecording
        | Step::AssertScreenshot(..)
        | Step::AssertCondition(..)
        | Step::ExtractWithAI(..)
        | Step::ExpectSignal(..)
        | Step::ExpectSignals(..)
        | Step::ExpectLogClean
        | Step::Fixture(..)
        | Step::Pinch(crate::PinchArgs {
            at: crate::PinchAt::Point(_),
            ..
        }) => vec![],
    }
}

/// The form this selector is, when it is one the tree cannot read and
/// it stands alone.
///
/// Not walking a `fallback:` chain: one with a readable layer that matches
/// works, and when the whole chain misses the failure names the layer
/// that went unread.
#[must_use]
pub fn standalone_unreadable(selector: &Selector) -> Option<UnreadableForm> {
    match selector {
        Selector::OcrText { .. } => Some(UnreadableForm::OcrText),
        Selector::LocalizedText { .. } => Some(UnreadableForm::LocalizedText),
        Selector::AnchorRelative { .. } => Some(UnreadableForm::AnchorRelative),
        _ => None,
    }
}
