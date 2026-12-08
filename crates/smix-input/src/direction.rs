//! The four directions, and the one place a swipe direction becomes a gesture.

use serde::{Deserialize, Serialize};

/// One of four directions. What the word names depends on the verb
/// that takes it:
///
/// - `swipe` — the way the finger travels: `Up` drags the finger toward
///   the top of the screen, so the content follows it up and what is
///   below comes into view. [`Self::finger_path`] is the one place that
///   turns the word into a gesture.
/// - `scroll` and `scrollUntilVisible` — which way to go looking for
///   content: `Down` brings what is below into view, so the finger
///   travels the [`Self::opposite`] way. The runners' `/swipe-once` wire
///   carries this meaning and only scrolling sends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SwipeDirection {
    /// Toward the top of the screen.
    Up,
    /// Toward the bottom of the screen.
    Down,
    /// Toward the left edge.
    Left,
    /// Toward the right edge.
    Right,
}

/// One step of a bare scroll: which way it looks, and the path a finger
/// takes to bring that into view on a device with a touch screen. A
/// device without one is told where the scroll looks and uses that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenScroll {
    /// Which way to look for content.
    pub looking: SwipeDirection,
    /// Where the finger goes down, as shares of the screen.
    pub from: (f64, f64),
    /// Where the finger lifts.
    pub to: (f64, f64),
}

// where a screen-centred swipe starts and ends along its axis, as a share
// of the screen; the other axis stays in the middle
const SWIPE_LOW: f64 = 0.3;
const SWIPE_HIGH: f64 = 0.7;
const SWIPE_MID: f64 = 0.5;

impl SwipeDirection {
    /// Every direction, for callers that must cover all of them.
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    /// camelCase wire string (mirrors `roleSchema` style).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            SwipeDirection::Up => "up",
            SwipeDirection::Down => "down",
            SwipeDirection::Left => "left",
            SwipeDirection::Right => "right",
        }
    }

    /// The other way along the same axis: the way a finger travels to
    /// bring this side's content into view, which is how a scroll
    /// direction becomes a swipe direction.
    #[must_use]
    pub fn opposite(self) -> Self {
        match self {
            SwipeDirection::Up => SwipeDirection::Down,
            SwipeDirection::Down => SwipeDirection::Up,
            SwipeDirection::Left => SwipeDirection::Right,
            SwipeDirection::Right => SwipeDirection::Left,
        }
    }

    /// A swipe whose finger travels this way across the middle of the
    /// screen, as normalised `(from, to)` points with y growing downward.
    ///
    /// Every `swipe` entry — flow, command line, MCP, the SDKs — gets its
    /// gesture here, so one word cannot be two gestures.
    #[must_use]
    pub fn finger_path(self) -> ((f64, f64), (f64, f64)) {
        match self {
            SwipeDirection::Up => ((SWIPE_MID, SWIPE_HIGH), (SWIPE_MID, SWIPE_LOW)),
            SwipeDirection::Down => ((SWIPE_MID, SWIPE_LOW), (SWIPE_MID, SWIPE_HIGH)),
            SwipeDirection::Left => ((SWIPE_HIGH, SWIPE_MID), (SWIPE_LOW, SWIPE_MID)),
            SwipeDirection::Right => ((SWIPE_LOW, SWIPE_MID), (SWIPE_HIGH, SWIPE_MID)),
        }
    }

    /// One step of a scroll that looks this way: the finger travels the
    /// [`Self::opposite`] way along [`Self::finger_path`].
    #[must_use]
    pub fn screen_scroll(self) -> ScreenScroll {
        let (from, to) = self.opposite().finger_path();
        ScreenScroll {
            looking: self,
            from,
            to,
        }
    }

    /// Where a finger that starts at `start` and travels this way lifts:
    /// the same travel as [`Self::finger_path`], kept on the screen
    /// because the runners refuse a point outside it.
    #[must_use]
    pub fn finger_end_from(self, start: (f64, f64)) -> (f64, f64) {
        let (from, to) = self.finger_path();
        (
            (start.0 + (to.0 - from.0)).clamp(0.0, 1.0),
            (start.1 + (to.1 - from.1)).clamp(0.0, 1.0),
        )
    }
}

impl std::str::FromStr for SwipeDirection {
    type Err = serde::de::value::Error;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        let wire = serde::de::value::StrDeserializer::<Self::Err>::new(name);
        Self::deserialize(wire)
            .map_err(|_| serde::de::Error::custom(format_args!("unknown direction: {name:?}")))
    }
}

impl std::fmt::Display for SwipeDirection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
