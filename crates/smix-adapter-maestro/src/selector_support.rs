//! Which verb reads which selector form, decided cell by cell.
//!
//! `ocrText:` (pixels), `localizedText:` (a locale map to pick from) and
//! `anchorRelative:` (a shifted coordinate) are not in the accessibility
//! tree: the verbs that read one do so above the resolver.
//!
//! Both matches are exhaustive: a new `Step` says which selector slots
//! it has, and a new slot whether it reads each form or refuses it by
//! name, before it compiles.

use crate::AnnotationPos;
use crate::Step;
use crate::annotate_bridge::annotation_positions;
use smix_selector::Selector;

/// A selector spelling the tree resolver cannot evaluate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnreadableForm {
    /// `ocrText:` — pixels, read by Vision (iOS) / ML Kit (Android).
    OcrText,
    /// `localizedText:` — a locale map, rewritten to `text:` first.
    LocalizedText,
    /// `anchorRelative:` — an anchor plus a shift, resolving to a point.
    AnchorRelative,
}

impl UnreadableForm {
    /// Every form, for the tests and the reconciliation scan.
    pub const ALL: [UnreadableForm; 3] = [
        UnreadableForm::OcrText,
        UnreadableForm::LocalizedText,
        UnreadableForm::AnchorRelative,
    ];

    /// The spelling as an author writes it.
    #[must_use]
    pub fn as_written(self) -> &'static str {
        match self {
            UnreadableForm::OcrText => "ocrText",
            UnreadableForm::LocalizedText => "localizedText",
            UnreadableForm::AnchorRelative => "anchorRelative",
        }
    }
}

/// One place a verb takes a selector.
///
/// A verb can have more than one, and they need not agree:
/// `extendedWaitUntil` reads OCR on its `visible:` slot and refuses it
/// on `notVisible:`, because "OCR did not find it" is evidence of
/// presence in one direction and not of absence in the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Slot {
    /// `tapOn:` — the element to tap.
    TapOnTarget,
    /// `repeatTap:` — the element to tap repeatedly.
    RepeatTapTarget,
    /// `doubleTapOn:` — the element to tap twice.
    DoubleTapTarget,
    /// `longPressOn:` — the element to hold.
    LongPressTarget,
    /// `inputText: { id, text }` — the field to type into.
    FillTarget,
    /// `copyTextFrom:` — the element to read.
    CopyTextSource,
    /// `assertVisible:` — the element that must be there.
    AssertVisibleTarget,
    /// `assertNotVisible:` — the element that must not be.
    AssertNotVisibleTarget,
    /// `extendedWaitUntil: { visible: }`.
    WaitVisibleTarget,
    /// `extendedWaitUntil: { notVisible: }`.
    WaitNotVisibleTarget,
    /// `scrollUntilVisible:` — the element to scroll to.
    ScrollTarget,
    /// `runFlow: { when: { visible / notVisible } }` — the gate.
    RunFlowGate,
    /// `takeScreenshot: { annotations: [{ at: <selector> }] }`.
    AnnotationAnchor,
    /// `swipe: { over: <selector>, from, to }` — the element whose box
    /// the swipe happens inside.
    SwipeOverTarget,
    /// `pinch: { over: <selector> }` — the element whose centre the two
    /// fingers meet at.
    PinchTarget,
    /// `hoverOn: <selector>` — the element the mouse pointer rests on.
    HoverTarget,
    /// `rightClickOn:`, `mouseWheel.on`, `mouseDrag.from` / `.to` — the
    /// element a mouse button or wheel acts at the centre of.
    MouseTarget,
    /// `rememberBounds:` / `assertBoundsUnchanged:` — the element whose
    /// box is measured.
    BoundsTarget,
    /// `neverVisible:` — the element that must not appear at any moment
    /// while the inner steps run.
    NeverVisibleTarget,
    /// `drag: { from: <selector>, to: <selector> }` — an end of the drag,
    /// taken at the element's centre.
    DragEnd,
    /// `stays: { visible: }` — the element that must be on screen at
    /// every reading.
    StaysVisibleTarget,
    /// `stays: { notVisible: }` — the element that must be off it at
    /// every reading.
    StaysNotVisibleTarget,
    /// `shown:` in `stays` and `extendedWaitUntil` — the element how much
    /// of which is on screen is measured.
    ShownTarget,
}

/// What a slot does with a form it cannot read from the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// The verb reads it, above the resolver.
    Dispatched,
    /// The verb cannot, and says so. The reason is shown to the author,
    /// so it says what this verb does about the form — never that some
    /// other layer handles it. "The adapter dispatches it" is the
    /// sentence that let `Fallback` match nothing for its whole
    /// existence, and it points away from the code that has to change.
    Refused(&'static str),
}

/// The selector slots this step carries. Exhaustive over `Step`: a new
/// variant does not compile until it answers.
#[must_use]
pub fn slots(step: &Step) -> &'static [Slot] {
    match step {
        Step::Optional(inner) => slots(inner),
        Step::UntilEffect { .. } => &[
            Slot::TapOnTarget,
            Slot::WaitVisibleTarget,
            Slot::WaitNotVisibleTarget,
        ],
        Step::TapOn { .. } => &[Slot::TapOnTarget],
        Step::RepeatTap { .. } => &[Slot::RepeatTapTarget],
        Step::DoubleTapOn { .. } => &[Slot::DoubleTapTarget],
        Step::LongPressOn { .. } => &[Slot::LongPressTarget],
        Step::InputTextInto { .. } | Step::SetText { .. } | Step::InputSecret { .. } => {
            &[Slot::FillTarget]
        }
        Step::CopyTextFrom { .. } => &[Slot::CopyTextSource],
        Step::RememberBounds { .. }
        | Step::AssertBoundsUnchanged { .. }
        | Step::AssertVideo { .. } => &[Slot::BoundsTarget],
        Step::AssertVisible { .. } => &[Slot::AssertVisibleTarget],
        Step::AssertNotVisible { .. } => &[Slot::AssertNotVisibleTarget],
        Step::NeverVisible { .. } => &[Slot::NeverVisibleTarget],
        Step::Stays { condition, .. } => match condition {
            crate::Condition::Visible(_) => &[Slot::StaysVisibleTarget],
            crate::Condition::NotVisible(_) => &[Slot::StaysNotVisibleTarget],
            crate::Condition::Shown(_) => &[Slot::ShownTarget],
        },
        Step::ExtendedWaitUntilShown { .. } => &[Slot::ShownTarget],
        Step::ExtendedWaitUntil { .. } => &[Slot::WaitVisibleTarget, Slot::WaitNotVisibleTarget],
        Step::ScrollUntilVisible { .. } => &[Slot::ScrollTarget],
        Step::RunFlowInline { .. } | Step::RunFlowConditional { .. } => &[Slot::RunFlowGate],
        Step::TakeScreenshot { .. } => &[Slot::AnnotationAnchor],
        Step::SwipeOver { .. } => &[Slot::SwipeOverTarget],
        Step::Pinch { .. } => &[Slot::PinchTarget],
        Step::Drag { .. } => &[Slot::DragEnd],
        Step::HoverOn { .. } => &[Slot::HoverTarget],
        Step::RightClickOn { .. } | Step::MouseWheel { .. } | Step::MouseDrag { .. } => {
            &[Slot::MouseTarget]
        }
        Step::TapAtPoint { .. }
        | Step::HoverAway
        | Step::SetWindowSize { .. }
        | Step::WebViewEval { .. }
        | Step::WaitForAnimationToEnd { .. }
        | Step::InputText { .. }
        | Step::PressKey { .. }
        | Step::PressKeyCombo(_)
        | Step::Back(_)
        | Step::RunFlow { .. }
        | Step::EraseText { .. }
        | Step::Swipe { .. }
        | Step::LaunchApp { .. }
        | Step::ClearAppData { .. }
        | Step::ResetAppData { .. }
        | Step::ClearUserDefaults { .. }
        | Step::OpenLink { .. }
        | Step::SendPush(_)
        | Step::StopApp
        | Step::Scroll
        | Step::HideKeyboard
        | Step::KillApp { .. }
        | Step::ClearState { .. }
        | Step::ClearKeychain
        | Step::SetClipboard { .. }
        | Step::PasteText { .. }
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
        | Step::SetEnvironment { .. }
        | Step::RotateCrown { .. }
        | Step::StartRecording { .. }
        | Step::StopRecording
        | Step::AssertScreenshot { .. }
        | Step::AssertCondition { .. }
        | Step::ExtractWithAI { .. }
        | Step::ExpectSignal { .. }
        | Step::ExpectSignals { .. }
        | Step::ExpectLogClean
        | Step::Fixture { .. } => &[],
    }
}

impl Slot {
    /// Every slot, for walking. The compiler holds the other side —
    /// `support` matches exhaustively, so a slot cannot exist without an
    /// answer for each form — and `every-cell-is-declared.py` compares
    /// this list against the `Slot::` names `slots()` actually hands
    /// out, because a list written by hand beside a list derived from
    /// the code is two truths waiting to disagree.
    pub const ALL: [Slot; 23] = [
        Slot::TapOnTarget,
        Slot::RepeatTapTarget,
        Slot::DoubleTapTarget,
        Slot::LongPressTarget,
        Slot::FillTarget,
        Slot::CopyTextSource,
        Slot::AssertVisibleTarget,
        Slot::AssertNotVisibleTarget,
        Slot::WaitVisibleTarget,
        Slot::WaitNotVisibleTarget,
        Slot::ScrollTarget,
        Slot::RunFlowGate,
        Slot::AnnotationAnchor,
        Slot::SwipeOverTarget,
        Slot::PinchTarget,
        Slot::HoverTarget,
        Slot::MouseTarget,
        Slot::BoundsTarget,
        Slot::NeverVisibleTarget,
        Slot::DragEnd,
        Slot::StaysVisibleTarget,
        Slot::StaysNotVisibleTarget,
        Slot::ShownTarget,
    ];
}

/// What this slot does with this form. Exhaustive over `Slot`: a new
/// slot does not compile until every form has an answer.
///
/// The `Dispatched` cells are checked against the code by
/// `every_cell_is_a_decision` — a cell that claims a dispatch the
/// runtime does not have would be a table agreeing with itself.
#[must_use]
pub fn support(slot: Slot, form: UnreadableForm) -> Support {
    use Slot as S;
    use UnreadableForm as F;
    match (slot, form) {
        // The yaml verb does not resolve a selector for an annotation
        // position at all — every form becomes (0, 0) with a warning —
        // so none of the three is read here, a locale map included.
        // Listed before the general locale rule because that rule is
        // true of every slot that resolves a selector, and this one
        // does not.
        (S::AnnotationAnchor, _) => Support::Refused(
            "an annotation position is not resolved from a selector: the yaml verb \
             draws at (0, 0) whatever you name. Write `at: { x, y }` or \
             `at: { nx, ny }`",
        ),

        // A locale map is a rewrite, not a capability: every slot that
        // resolves a selector does it, since 7.0.0.
        (_, F::LocalizedText) => Support::Dispatched,

        // `over:` needs the element's BOX — the swipe runs between two
        // points inside it — and OCR gives exactly that. The point of
        // the form is to stop a flow measuring the screen, and a text
        // found by its pixels has a box to measure against.
        (S::SwipeOverTarget, F::OcrText) => Support::Dispatched,
        // An anchor plus a shift resolves to a point, and a point has no
        // width to take three tenths of. Name the element whose box you
        // mean; if it has no accessibility identity at all, `swipe` with
        // `from`/`to` shares of the screen is the form for that, and it
        // is the one `over:` exists to let you stop using.
        (S::SwipeOverTarget, F::AnchorRelative) => Support::Refused(
            "an anchor plus a shift is a point, and a swipe inside a box needs              the box: there is nothing to take a share of. Name the element              itself, or use `swipe: { from, to }` if it has no identity to name",
        ),

        // An end of a drag is a place: the middle of the text OCR reads,
        // or the point an anchor plus a shift names, does as well as an
        // element's centre.
        (S::DragEnd, F::OcrText | F::AnchorRelative) => Support::Dispatched,

        // The centre comes from the element's box in the accessibility
        // tree; neither of these is read there.
        (S::PinchTarget, F::OcrText) => Support::Refused(
            "pinch finds the element's centre in the accessibility tree and does not \
             look for text in the pixels. Name the element by id, text, label or role, \
             or give the point with `at: \"X%,Y%\"`",
        ),
        (S::PinchTarget, F::AnchorRelative) => Support::Refused(
            "an anchor plus a shift is already a point; give that point as \
             `at: \"X%,Y%\"`, or name the element to pinch over",
        ),

        // The pointer rests on the element's centre, taken from its box in
        // the accessibility tree.
        (S::HoverTarget, F::OcrText) => Support::Refused(
            "hoverOn finds the element's centre in the accessibility tree and does \
             not look for text in the pixels. Name the element by id, text, label or role",
        ),
        (S::HoverTarget, F::AnchorRelative) => Support::Refused(
            "an anchor plus a shift is a point, and hoverOn rests the pointer on an \
             element; name the element to hover",
        ),
        (S::MouseTarget, F::OcrText) => Support::Refused(
            "a mouse step finds the element's centre in the accessibility tree and does \
             not look for text in the pixels. Name the element by id, text, label or role",
        ),
        (S::MouseTarget, F::AnchorRelative) => Support::Refused(
            "an anchor plus a shift is a point, and a mouse step acts on an element; \
             name the element",
        ),

        // Tapping is where a coordinate is enough. OCR gives a box and
        // an anchor plus a shift gives a point, and a tap is the one
        // thing you can do with a point.
        (S::TapOnTarget, F::OcrText | F::AnchorRelative) => Support::Dispatched,

        (S::RepeatTapTarget, F::OcrText) => Support::Refused(
            "repeatTap resolves once and taps the same element N times, and a \
             text found by OCR has a box rather than an element to hold on to. \
             Use `tapOn` with `ocrText:` inside a `repeat:`, which re-reads the \
             screen each time",
        ),
        (S::RepeatTapTarget, F::AnchorRelative) => Support::Refused(
            "repeatTap holds one resolved element across its taps, and an anchor \
             plus a shift is a point recomputed from the screen. Use `tapOn` with \
             `anchorRelative:` inside a `repeat:`",
        ),

        (S::DoubleTapTarget | S::LongPressTarget, F::OcrText | F::AnchorRelative) => {
            Support::Dispatched
        }

        (S::FillTarget, F::OcrText | F::AnchorRelative) => Support::Dispatched,

        (S::CopyTextSource, F::OcrText) => Support::Refused(
            "copyTextFrom reads the element's own text, and OCR returns what the \
             pixels look like rather than what the element holds — a masked field \
             would yield bullets and a truncated label its ellipsis. Name the \
             element by id, text, label or role",
        ),
        (S::CopyTextSource, F::AnchorRelative) => Support::Refused(
            "copyTextFrom reads an element, and an anchor plus a shift is a point; \
             there is no text at a coordinate. Name the element itself",
        ),

        (S::AssertVisibleTarget | S::WaitVisibleTarget | S::ScrollTarget, F::OcrText) => {
            Support::Dispatched
        }
        (S::AssertVisibleTarget | S::WaitVisibleTarget | S::ScrollTarget, F::AnchorRelative) => {
            Support::Refused(
                "an anchor plus a shift names a place, not an element, so there is \
                 nothing there to be visible. Assert on the anchor itself, or tap \
                 the point and check what the tap reached",
            )
        }

        (
            S::AssertNotVisibleTarget | S::WaitNotVisibleTarget | S::NeverVisibleTarget,
            F::OcrText,
        ) => Support::Refused(
            "OCR not finding text is not evidence that it is absent: recognition \
             misses low contrast, small type and partial occlusion, and reporting \
             those as absence would be a pass with nothing behind it. Name the \
             element by id, text, label or role",
        ),
        (
            S::AssertNotVisibleTarget | S::WaitNotVisibleTarget | S::NeverVisibleTarget,
            F::AnchorRelative,
        ) => Support::Refused(
            "an anchor plus a shift names a place, not an element, so there is \
                 nothing there to be absent",
        ),

        // Both bounds verbs measure an element's box and compare it, and
        // neither of these two forms names an element with a box to
        // measure.
        (S::BoundsTarget, F::OcrText) => Support::Refused(
            "a box found by OCR follows the rendered glyphs — antialiasing and \
             hinting move it by a pixel on their own — so comparing it to the \
             pixel would measure the recognizer rather than the layout. Name the \
             element by id, text, label or role",
        ),
        (S::BoundsTarget, F::AnchorRelative) => Support::Refused(
            "an anchor plus a shift is a point, and a point has no box to \
             remember or to compare. Name the element itself",
        ),

        // `stays` reads the accessibility tree at every look, as fast as
        // the device answers; it does not recognise text in a screenshot
        // each time.
        (S::StaysVisibleTarget, F::OcrText) => Support::Refused(
            "stays reads the accessibility tree at every look and does not look for \
             text in the pixels. Name the element by id, text, label or role",
        ),
        (S::StaysVisibleTarget, F::AnchorRelative) => Support::Refused(
            "an anchor plus a shift names a place, not an element, so there is \
             nothing there to stay visible. Hold the anchor itself",
        ),
        (S::StaysNotVisibleTarget, F::OcrText) => Support::Refused(
            "OCR not finding text is not evidence that it is absent: recognition \
             misses low contrast, small type and partial occlusion. Name the \
             element by id, text, label or role",
        ),
        (S::StaysNotVisibleTarget, F::AnchorRelative) => Support::Refused(
            "an anchor plus a shift names a place, not an element, so there is \
             nothing there to be absent",
        ),
        // how much of an element shows is its frame against the screen,
        // and neither form names an element with a frame
        (S::ShownTarget, F::OcrText) => Support::Refused(
            "how much of an element shows is measured on its frame in the \
             accessibility tree, and text found by OCR has only the box of what \
             is already on screen. Name the element by id, text, label or role",
        ),
        (S::ShownTarget, F::AnchorRelative) => Support::Refused(
            "an anchor plus a shift is a point, and a point has no frame part of \
             which could show. Name the element itself",
        ),

        (S::RunFlowGate, F::OcrText) => Support::Dispatched,
        (S::RunFlowGate, F::AnchorRelative) => Support::Refused(
            "a gate asks whether an element is on screen, and an anchor plus a \
             shift is a place. Gate on the anchor itself",
        ),
    }
}

/// Each selector this step carries, with the slot it sits in.
///
/// Exhaustive over `Step` for the same reason `slots` is: a variant
/// that carries a selector and says nothing here would be checked by
/// nothing.
#[must_use]
pub fn slot_selectors(step: &Step) -> Vec<(Slot, &Selector)> {
    match step {
        Step::Optional(inner) => slot_selectors(inner),
        Step::UntilEffect {
            action,
            until,
            until_visible,
            ..
        } => {
            let mut v = slot_selectors(action);
            let slot = if *until_visible {
                Slot::WaitVisibleTarget
            } else {
                Slot::WaitNotVisibleTarget
            };
            v.push((slot, until));
            v
        }
        Step::TapOn { selector, .. } => vec![(Slot::TapOnTarget, selector)],
        Step::SwipeOver { selector, .. } => vec![(Slot::SwipeOverTarget, selector)],
        Step::Drag { from, to, .. } => vec![(Slot::DragEnd, from), (Slot::DragEnd, to)],
        Step::Pinch {
            at: crate::PinchAt::Over(selector),
            ..
        } => vec![(Slot::PinchTarget, selector)],
        Step::HoverOn { selector } => vec![(Slot::HoverTarget, selector)],
        Step::RightClickOn { selector } | Step::MouseWheel { selector, .. } => {
            vec![(Slot::MouseTarget, selector)]
        }
        Step::MouseDrag { from, to } => {
            let mut v = vec![(Slot::MouseTarget, from)];
            if let crate::MouseDragTo::Element(sel) = to {
                v.push((Slot::MouseTarget, sel));
            }
            v
        }
        Step::RepeatTap { selector, .. } => vec![(Slot::RepeatTapTarget, selector)],
        Step::DoubleTapOn { selector, .. } => vec![(Slot::DoubleTapTarget, selector)],
        Step::LongPressOn { selector, .. } => vec![(Slot::LongPressTarget, selector)],
        Step::InputTextInto { selector, .. } => vec![(Slot::FillTarget, selector)],
        Step::SetText { selector, .. } | Step::InputSecret { selector, .. } => selector
            .iter()
            .map(|selector| (Slot::FillTarget, selector))
            .collect(),
        Step::CopyTextFrom { selector, .. } => vec![(Slot::CopyTextSource, selector)],
        Step::RememberBounds { selector, .. }
        | Step::AssertBoundsUnchanged { selector, .. }
        | Step::AssertVideo { selector, .. } => {
            vec![(Slot::BoundsTarget, selector)]
        }
        Step::AssertVisible { selector, .. } => vec![(Slot::AssertVisibleTarget, selector)],
        Step::NeverVisible { selector, .. } => vec![(Slot::NeverVisibleTarget, selector)],
        // the inner steps' selectors are checked as each of them runs
        Step::Stays { condition, .. } => vec![(
            match condition {
                crate::Condition::Visible(_) => Slot::StaysVisibleTarget,
                crate::Condition::NotVisible(_) => Slot::StaysNotVisibleTarget,
                crate::Condition::Shown(_) => Slot::ShownTarget,
            },
            condition.selector(),
        )],
        Step::ExtendedWaitUntilShown { shown, .. } => vec![(Slot::ShownTarget, &shown.selector)],
        Step::AssertNotVisible { selector, .. } => {
            vec![(Slot::AssertNotVisibleTarget, selector)]
        }
        Step::ExtendedWaitUntil {
            selector,
            expect_visible,
            ..
        } => vec![(
            if *expect_visible {
                Slot::WaitVisibleTarget
            } else {
                Slot::WaitNotVisibleTarget
            },
            selector,
        )],
        Step::ScrollUntilVisible { selector, .. } => vec![(Slot::ScrollTarget, selector)],
        Step::RunFlowInline { when, .. } | Step::RunFlowConditional { when, .. } => when
            .iter()
            .flat_map(|c| c.visible.iter().chain(c.not_visible.iter()))
            .map(|s| (Slot::RunFlowGate, s))
            .collect(),
        Step::TakeScreenshot { annotations, .. } => annotations
            .iter()
            .flat_map(annotation_positions)
            .filter_map(|pos| match pos {
                AnnotationPos::Selector(sel) => Some((Slot::AnnotationAnchor, sel)),
                AnnotationPos::Pixel { .. } | AnnotationPos::Normalized { .. } => None,
            })
            .collect(),
        Step::TapAtPoint { .. }
        | Step::HoverAway
        | Step::SetWindowSize { .. }
        | Step::WebViewEval { .. }
        | Step::WaitForAnimationToEnd { .. }
        | Step::InputText { .. }
        | Step::PressKey { .. }
        | Step::PressKeyCombo(_)
        | Step::Back(_)
        | Step::RunFlow { .. }
        | Step::EraseText { .. }
        | Step::Swipe { .. }
        | Step::LaunchApp { .. }
        | Step::ClearAppData { .. }
        | Step::ResetAppData { .. }
        | Step::ClearUserDefaults { .. }
        | Step::OpenLink { .. }
        | Step::SendPush(_)
        | Step::StopApp
        | Step::Scroll
        | Step::HideKeyboard
        | Step::KillApp { .. }
        | Step::ClearState { .. }
        | Step::ClearKeychain
        | Step::SetClipboard { .. }
        | Step::PasteText { .. }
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
        | Step::SetEnvironment { .. }
        | Step::RotateCrown { .. }
        | Step::StartRecording { .. }
        | Step::StopRecording
        | Step::AssertScreenshot { .. }
        | Step::AssertCondition { .. }
        | Step::ExtractWithAI { .. }
        | Step::ExpectSignal { .. }
        | Step::ExpectSignals { .. }
        | Step::ExpectLogClean
        | Step::Fixture { .. }
        | Step::Pinch {
            at: crate::PinchAt::Point(_),
            ..
        } => vec![],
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
