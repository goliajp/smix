//! Why a touch was not sent, on a screen that was read.

use super::ExpectationFailure;
use smix_error::FailureCode;

/// What kept a touch from being sent. Only ever said of a screen that was
/// read: what could not be seen is not known to be any of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyUntouched {
    /// No element answers to the selector.
    NotThere,
    /// The element is there and no part of it shows on the screen.
    OffScreen,
    /// Something over the element would take the touch.
    Covered,
    /// The element had not held still when the time ran out.
    StillMoving,
    /// The runner found the element and says no touch reaches it, without
    /// saying whether something covers it or it is off the screen.
    OutOfReach,
}

impl WhyUntouched {
    /// The word `--json` and `run-summary.json` carry.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotThere => "notThere",
            Self::OffScreen => "offScreen",
            Self::Covered => "covered",
            Self::StillMoving => "stillMoving",
            Self::OutOfReach => "outOfReach",
        }
    }
}

/// A touch that was not sent: why, and what covers the element when that is
/// the reason and it is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Untouched {
    /// What kept it off.
    pub why: WhyUntouched,
    /// What lies over the element, when that is known.
    pub by: Option<String>,
}

impl From<WhyUntouched> for Untouched {
    fn from(why: WhyUntouched) -> Self {
        Untouched { why, by: None }
    }
}

impl Untouched {
    /// Covered, by what `by` names.
    #[must_use]
    pub fn covered_by(by: impl Into<String>) -> Self {
        Untouched {
            why: WhyUntouched::Covered,
            by: Some(by.into()),
        }
    }
}

impl ExpectationFailure {
    /// Whether the last look read a screen without the app: nothing is known
    /// of the element, nothing was touched, and a later look may read it.
    #[must_use]
    pub fn read_no_app(&self) -> bool {
        self.unread_looks.is_some()
            && matches!(
                self.code,
                FailureCode::ScreenNotRead | FailureCode::AppNotInForeground
            )
    }

    /// This failure, saying that no touch was sent and why.
    #[must_use]
    pub fn sent_no_touch(mut self, why: impl Into<Untouched>) -> Self {
        self.untouched = Some(why.into());
        self
    }
}
