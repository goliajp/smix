use crate::*;

/// Arguments for [`Step::TapOn`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TapOnArgs {
    /// Resolved selector — parser converts the yaml short / full form
    /// to a [`smix_selector::Selector`].
    pub selector: Selector,
    /// Skipped, not failed, when the target can be read and not touched.
    #[serde(default)]
    pub optional: bool,
    /// Explicit dispatch-mechanism override
    /// (`dispatch: xcui | daemonProxy`). `None` = default routing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch: Option<TapDispatch>,
    /// How long the target is looked for, in milliseconds; zero is one look,
    /// `None` the usual bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// Arguments for [`Step::UntilEffect`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UntilEffectArgs {
    /// The tap or key press.
    pub action: Box<Step>,
    /// What shows (or goes) when it worked.
    pub until: Selector,
    /// `visible:` (true) or `notVisible:` (false).
    pub until_visible: bool,
    /// How long the effect has to show after each attempt, ms.
    pub within_ms: u64,
    /// How many more times the action may be done.
    pub retries: u32,
}

/// Arguments for [`Step::TapAtPoint`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TapAtPointArgs {
    /// Normalized X (0.0 = left, 1.0 = right).
    pub nx: f64,
    /// Normalized Y (0.0 = top, 1.0 = bottom).
    pub ny: f64,
}

/// Arguments for [`Step::ScrollUntilVisible`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScrollUntilVisibleArgs {
    /// Selector to find.
    pub selector: Selector,
    /// Direction (`up` / `down` / `left` / `right`).
    pub direction: String,
    /// `visibilityPercentage` / `centerElement` / `timeout`.
    #[serde(
        default,
        with = "scroll_until_serde",
        skip_serializing_if = "is_default_until"
    )]
    pub until: smix_driver::ScrollUntil,
    /// `label` / `optional`.
    #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
    pub opts: BlockOptions,
}

/// Arguments for [`Step::Swipe`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwipeArgs {
    /// Start point (normalized coords).
    pub from: (f64, f64),
    /// End point (normalized coords).
    pub to: (f64, f64),
}

/// Arguments for [`Step::SwipeOver`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwipeOverArgs {
    /// The element whose box the swipe happens inside.
    pub selector: Selector,
    /// Start, as a share of the element's box. `(0.5, 0.3)` is
    /// halfway across and three tenths down.
    pub from: (f64, f64),
    /// End, same frame of reference.
    pub to: (f64, f64),
}

/// Arguments for [`Step::Pinch`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinchArgs {
    /// Where the two fingers' midpoint is.
    pub at: PinchAt,
    /// How far apart the fingers start and end.
    pub spans: smix_input::PinchSpans,
    /// Length of the pinch, in milliseconds.
    pub duration_ms: u64,
    /// A drag after the pinch, fingers still down.
    pub pan: Option<smix_input::Pan>,
    /// How the fingers reach the start before the counted pinch.
    #[serde(default)]
    pub run_up: smix_input::RunUp,
}

/// Arguments for [`Step::HoverOn`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoverOnArgs {
    /// The element to rest the pointer on.
    pub selector: Selector,
}

/// Arguments for [`Step::RightClickOn`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RightClickOnArgs {
    /// The element to right-click.
    pub selector: Selector,
}

/// Arguments for [`Step::MouseWheel`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MouseWheelArgs {
    /// The element the pointer is over.
    pub selector: Selector,
    /// Away from the user (content scrolls toward its start) when
    /// true; toward the user when false.
    pub up: bool,
    /// Notches turned, 1 to 100.
    pub notches: u32,
    /// Ctrl held, which apps read as zoom.
    pub ctrl: bool,
}

/// Arguments for [`Step::MouseDrag`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MouseDragArgs {
    /// The element the button goes down on.
    pub from: Selector,
    /// Where it comes up.
    pub to: MouseDragTo,
}

/// Arguments for [`Step::Drag`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DragArgs {
    /// Where the finger goes down.
    pub from: Selector,
    /// Where it lifts.
    pub to: Selector,
    /// Milliseconds still at `from` before moving.
    pub hold_ms: u64,
    /// Milliseconds the move takes.
    pub duration_ms: u64,
    /// Milliseconds still at `to` before lifting.
    pub release_ms: u64,
}

/// Arguments for [`Step::DoubleTapOn`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DoubleTapOnArgs {
    /// Selector picking the tap target.
    pub selector: Selector,
    /// Skipped, not failed, when the target can be read and not touched.
    #[serde(default)]
    pub optional: bool,
    /// How long the target is looked for, in milliseconds; zero is one look,
    /// `None` the usual bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// Arguments for [`Step::RepeatTap`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RepeatTapArgs {
    /// Selector picking the tap target.
    pub selector: Selector,
    /// How many touches.
    pub times: u32,
    /// Milliseconds between touches; `None` takes the runner default.
    pub interval_ms: Option<u32>,
    /// Milliseconds each touch is held; `None` takes the default.
    pub hold_ms: Option<u32>,
    /// How long the target is looked for, in milliseconds; zero is one look,
    /// `None` the usual bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// Arguments for [`Step::LongPressOn`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LongPressOnArgs {
    /// Selector picking the press target.
    pub selector: Selector,
    /// Press duration in milliseconds (default 500 per maestro doc).
    pub duration_ms: u64,
    /// Capture frames of the held state while the touch is down.
    pub capture_during: bool,
    /// Skipped, not failed, when the target can be read and not touched.
    #[serde(default)]
    pub optional: bool,
    /// How long the target is looked for, in milliseconds; zero is one look,
    /// `None` the usual bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}
