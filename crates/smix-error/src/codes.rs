use serde::{Deserialize, Serialize};

/// All failure codes smix surfaces back to the SDK / MCP / CLI
/// (SCREAMING_SNAKE_CASE wire).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
// non_exhaustive so a new code is additive rather than a major; the guard
// that makes one fail to compile until it is thought about lives inside
// this crate (`the_vocabulary_is_pinned`), where the match stays exhaustive.
#[non_exhaustive]
pub enum FailureCode {
    /// Selector matched zero elements in the visible tree.
    ElementNotFound,
    /// Element matched but failed the visibility filter.
    NotVisible,
    /// Element matched but `enabled = false`.
    NotEnabled,
    /// Selector matched multiple elements (when uniqueness was required).
    Ambiguous,
    /// Operation exceeded the implicit-wait budget.
    Timeout,
    /// `expect` assertion (e.g. `toHaveText`) did not hold.
    AssertionFailed,
    /// Target app exited or never launched.
    AppNotRunning,
    /// Simulator device is not booted.
    SimulatorNotBooted,
    /// The touch was synthesised, and it did not land inside the
    /// element the selector matched.
    ///
    /// Distinct from `ElementNotFound` because the two send a reader
    /// somewhere different: not-found means fix the selector, missed
    /// means the element was there and the touch went elsewhere — a
    /// stale frame, or something moved between the tree fetch and the
    /// tap.
    TapMissed,
    /// The screen is described in one coordinate space and the touch
    /// would be delivered in another, so no aim can land where the tree
    /// says the element is.
    ///
    /// Distinct from `TapMissed`, and the distinction is the whole
    /// point: a miss says the element was there and the touch went
    /// elsewhere, which invites another attempt with a better point.
    /// There is no better point here — whatever is passed gets
    /// recomputed against the app's frame and then read against the
    /// device's. Retrying is the trap, and the consumer who found this
    /// spent an afternoon in it.
    CoordinateSpaceMismatch,
    /// Catch-all for runner / driver / IO failures.
    DriverError,
    /// The device's capture path is under load and refusing frames for a
    /// stated window — the screenshot pacer's circuit is open.
    ///
    /// Separate from [`Self::DriverError`] because the two want opposite
    /// responses and only one of them is a defect. A driver error means
    /// something is broken; this means "not now, try again shortly", and
    /// a caller with time left can simply keep waiting. It arrived as a
    /// `DriverError` until 7.1, which is how a consumer's release gate
    /// met it: `FAIL [DRIVER_ERROR]` from `waitForAnimationToEnd`, a
    /// verb whose entire meaning is to wait.
    CaptureBackpressure,
    /// The app has no window in front — another app or the home screen is
    /// there — so its elements cannot be read. Unlike [`Self::AppNotRunning`]
    /// nothing crashed: bring it back with launchApp or its notification.
    AppNotInForeground,
    /// An absence could not be judged: the tree read held no application
    /// window, or an application window that could not be read, so a
    /// target missing from it may still be on screen. Not a verdict on the
    /// screen; looking again once the app's window is back answers it.
    ScreenNotRead,
}

impl FailureCode {
    /// Stable uppercase spelling used in wire errors and the CLI.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            FailureCode::ElementNotFound => "ELEMENT_NOT_FOUND",
            FailureCode::NotVisible => "NOT_VISIBLE",
            FailureCode::NotEnabled => "NOT_ENABLED",
            FailureCode::Ambiguous => "AMBIGUOUS",
            FailureCode::Timeout => "TIMEOUT",
            FailureCode::AssertionFailed => "ASSERTION_FAILED",
            FailureCode::AppNotRunning => "APP_NOT_RUNNING",
            FailureCode::SimulatorNotBooted => "SIMULATOR_NOT_BOOTED",
            FailureCode::TapMissed => "TAP_MISSED",
            FailureCode::CoordinateSpaceMismatch => "COORDINATE_SPACE_MISMATCH",
            FailureCode::DriverError => "DRIVER_ERROR",
            FailureCode::CaptureBackpressure => "CAPTURE_BACKPRESSURE",
            FailureCode::AppNotInForeground => "APP_NOT_IN_FOREGROUND",
            FailureCode::ScreenNotRead => "SCREEN_NOT_READ",
        }
    }

    /// Every code, once.
    ///
    /// The one list: the SDK parity test and the errors guide read it
    /// rather than keeping their own (a copy outside this crate let
    /// `CaptureBackpressure` ship in 7.1 with no SDK declaring it, since
    /// `#[non_exhaustive]` makes an outside `match` accept anything).
    /// `the_vocabulary_is_pinned` guards it with an exhaustive match here.
    pub const ALL: &'static [FailureCode] = &[
        FailureCode::ElementNotFound,
        FailureCode::NotVisible,
        FailureCode::NotEnabled,
        FailureCode::Ambiguous,
        FailureCode::Timeout,
        FailureCode::AssertionFailed,
        FailureCode::AppNotRunning,
        FailureCode::SimulatorNotBooted,
        FailureCode::TapMissed,
        FailureCode::CoordinateSpaceMismatch,
        FailureCode::DriverError,
        FailureCode::CaptureBackpressure,
        FailureCode::AppNotInForeground,
        FailureCode::ScreenNotRead,
    ];

    /// Whether the target may be outside the app's tree altogether — on a
    /// system popup or a notification banner — so those are worth a look.
    pub fn may_be_outside_the_app(self) -> bool {
        match self {
            FailureCode::ElementNotFound
            | FailureCode::NotVisible
            | FailureCode::AppNotInForeground => true,
            FailureCode::NotEnabled
            | FailureCode::Ambiguous
            | FailureCode::Timeout
            | FailureCode::AssertionFailed
            | FailureCode::AppNotRunning
            | FailureCode::SimulatorNotBooted
            | FailureCode::TapMissed
            | FailureCode::CoordinateSpaceMismatch
            | FailureCode::DriverError
            | FailureCode::CaptureBackpressure
            | FailureCode::ScreenNotRead => false,
        }
    }

    /// Whether a target looked for until a bound failed with this code
    /// because the bound ran out: it was not there, or still under
    /// something, at the last look.
    pub fn ends_a_look(self) -> bool {
        match self {
            FailureCode::ElementNotFound | FailureCode::NotVisible => true,
            FailureCode::NotEnabled
            | FailureCode::Ambiguous
            | FailureCode::Timeout
            | FailureCode::AssertionFailed
            | FailureCode::AppNotRunning
            | FailureCode::SimulatorNotBooted
            | FailureCode::TapMissed
            | FailureCode::CoordinateSpaceMismatch
            | FailureCode::DriverError
            | FailureCode::CaptureBackpressure
            | FailureCode::AppNotInForeground
            | FailureCode::ScreenNotRead => false,
        }
    }

    /// Whether a look failed with this code because the app was not on the
    /// screen it read.
    pub fn read_no_app(self) -> bool {
        match self {
            FailureCode::ScreenNotRead | FailureCode::AppNotInForeground => true,
            FailureCode::ElementNotFound
            | FailureCode::NotVisible
            | FailureCode::NotEnabled
            | FailureCode::Ambiguous
            | FailureCode::Timeout
            | FailureCode::AssertionFailed
            | FailureCode::AppNotRunning
            | FailureCode::SimulatorNotBooted
            | FailureCode::TapMissed
            | FailureCode::CoordinateSpaceMismatch
            | FailureCode::DriverError
            | FailureCode::CaptureBackpressure => false,
        }
    }

    /// Whether this code is a verdict on the target of an action: not
    /// there, under something, not to be acted on, more than one, or not
    /// what the touch reached. No text was typed in it then; a clear sent
    /// earlier in the same action may have gone out.
    pub fn judges_the_target(self) -> bool {
        match self {
            FailureCode::ElementNotFound
            | FailureCode::NotVisible
            | FailureCode::NotEnabled
            | FailureCode::Ambiguous
            | FailureCode::TapMissed
            | FailureCode::CoordinateSpaceMismatch => true,
            FailureCode::Timeout
            | FailureCode::AssertionFailed
            | FailureCode::AppNotRunning
            | FailureCode::AppNotInForeground
            | FailureCode::SimulatorNotBooted
            | FailureCode::CaptureBackpressure
            | FailureCode::DriverError
            | FailureCode::ScreenNotRead => false,
        }
    }

    /// Whether this code is a verdict about the screen, as opposed to
    /// smix being unable to look at it. An `optional` step skips only a
    /// verdict, and an end-to-end check judges a flow by its own rule only
    /// on one — a runner answering garbage once read as "the scroll stopped
    /// in the wrong place". Exhaustive, so a new code must pick a side.
    pub fn judges_the_screen(self) -> bool {
        match self {
            FailureCode::ElementNotFound
            | FailureCode::NotVisible
            | FailureCode::NotEnabled
            | FailureCode::Ambiguous
            | FailureCode::Timeout
            | FailureCode::AssertionFailed
            | FailureCode::TapMissed
            | FailureCode::CoordinateSpaceMismatch => true,
            FailureCode::AppNotRunning
            | FailureCode::SimulatorNotBooted
            | FailureCode::DriverError
            | FailureCode::CaptureBackpressure
            | FailureCode::AppNotInForeground
            | FailureCode::ScreenNotRead => false,
        }
    }
}
