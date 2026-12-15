//! `POST /fill` with the whole text at a pace, and how long that takes.
//!
//! The host used to post one character per request, 50 ms apart, so that
//! a React Native field's JS thread heard each key before the next: the
//! daemon types at up to 200 a second, and a field typed that fast kept
//! only its first two or three. A request costs a round trip and an
//! existence check, about 0.33 s on a consumer's simulator, so a
//! 112-character sign-in sent 112 requests. The runner now takes the
//! pace and types the whole text in one request.

use std::time::Duration;

use serde::Serialize;

use crate::route_limits::{
    CLEAR_BOUND_MS, CLEAR_RUNS, IOS_DELETE_KEY_MS, TYPED_READ_BOUND_MS, TYPED_READ_REST_MS,
};
use crate::{HttpRunnerClient, IncludeScope, RunnerKeyboardResult, RunnerTransportError, Selector};

/// Keystrokes a second for a paced fill — maestro types at this rate on
/// iOS, React Native fields among the apps it drives.
pub const FILL_PACE: u32 = 10;

/// One automation stall inside `/fill` before any key goes in: an
/// existence check measured at 17.9 s on CI, rounded up.
const FILL_STALL: Duration = Duration::from_secs(20);

/// How long the Apple runner looks for an element holding keyboard focus,
/// or a keyboard, before a fill of the focused element types or refuses:
/// `FocusArrival.fillBudget` in the runner.
const FOCUS_WAIT: Duration = Duration::from_secs(2);

/// Deletes one run of a clear sends at most: the field's own length and
/// four more, which this side cannot know; a long field is assumed.
const CLEAR_KEYS: u64 = 68;

/// How long `/fill` may take to type `text` at `pace` keystrokes a
/// second, clearing first when `clear_first`: the stall, the wait for
/// focus and `focus_bound` (zero when the request names no tapped element),
/// every key, the clear's `clear_bound` when it clears, then `read_bound`.
pub fn paced_fill_budget(
    text: &str,
    pace: u32,
    clear_first: bool,
    read_bound: Duration,
    clear_bound: Duration,
    focus_bound: Duration,
) -> Duration {
    let keys = u64::try_from(text.chars().count()).unwrap_or(u64::MAX)
        + if clear_first {
            CLEAR_RUNS * CLEAR_KEYS
        } else {
            0
        };
    let per_key_ms = 1000 / u64::from(pace.max(1));
    let cleared = if clear_first {
        clear_bound
    } else {
        Duration::ZERO
    };
    (FILL_STALL + FOCUS_WAIT)
        .saturating_add(focus_bound)
        .saturating_add(Duration::from_millis(keys.saturating_mul(per_key_ms)))
        .saturating_add(cleared)
        .saturating_add(read_bound)
}

/// How long iOS `/clear` may take: `focus_bound` (zero when the request
/// names no tapped element), the reads of the cleared field, and two runs
/// of delete keys at the runner's own rate.
pub fn clear_budget(clear_bound: Duration, focus_bound: Duration) -> Duration {
    focus_bound
        .saturating_add(clear_bound)
        .saturating_add(Duration::from_millis(
            CLEAR_RUNS * CLEAR_KEYS * IOS_DELETE_KEY_MS,
        ))
}

/// The bounds every typed request carries, as the runners read them.
#[derive(Serialize)]
pub(crate) struct ReadBounds {
    #[serde(rename = "readIntervalMs")]
    read_interval_ms: u64,
    #[serde(rename = "readBoundMs")]
    read_bound_ms: u64,
    #[serde(rename = "clearBoundMs")]
    clear_bound_ms: u64,
}

impl ReadBounds {
    pub(crate) const OF_THE_TABLE: ReadBounds = ReadBounds {
        read_interval_ms: TYPED_READ_REST_MS,
        read_bound_ms: TYPED_READ_BOUND_MS,
        clear_bound_ms: CLEAR_BOUND_MS,
    };

    pub(crate) fn read_bound(&self) -> Duration {
        Duration::from_millis(self.read_bound_ms)
    }

    pub(crate) fn clear_bound(&self) -> Duration {
        Duration::from_millis(self.clear_bound_ms)
    }
}

#[derive(Serialize)]
struct Req<'a> {
    selector: &'a Selector,
    text: &'a str,
    #[serde(rename = "clearFirst")]
    clear_first: bool,
    #[serde(rename = "typingFrequency")]
    typing_frequency: u32,
    #[serde(flatten)]
    bounds: &'a ReadBounds,
}

impl HttpRunnerClient {
    /// `POST /fill` of the whole `text` at `pace` keystrokes a second.
    /// A runner that predates `typingFrequency` ignores it and types at
    /// full speed.
    pub async fn fill_paced(
        &self,
        selector: &Selector,
        text: &str,
        include: Option<IncludeScope>,
        clear_first: bool,
        pace: u32,
    ) -> Result<RunnerKeyboardResult, RunnerTransportError> {
        let bounds = &ReadBounds::OF_THE_TABLE;
        let wait = crate::route_limits::wait_for_request(
            "/fill",
            paced_fill_budget(
                text,
                pace,
                clear_first,
                bounds.read_bound(),
                bounds.clear_bound(),
                Duration::ZERO,
            ),
            self.auto_activate,
        )?;
        self.json_post_within(
            "/fill",
            &Req {
                selector,
                text,
                clear_first,
                typing_frequency: pace,
                bounds,
            },
            include,
            wait,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const READ: Duration = Duration::from_millis(TYPED_READ_BOUND_MS);
    const CLEARED: Duration = Duration::from_millis(CLEAR_BOUND_MS);
    const FOCUS: Duration = Duration::from_millis(crate::route_limits::ANDROID_FOCUS_SETTLE_MS);

    #[test]
    fn the_budget_is_the_stall_the_wait_for_focus_and_every_key_at_the_pace() {
        let none = Duration::ZERO;
        assert_eq!(
            paced_fill_budget("abc", 10, true, READ, CLEARED, none),
            FILL_STALL
                + FOCUS_WAIT
                + Duration::from_millis((3 + CLEAR_RUNS * CLEAR_KEYS) * 100)
                + CLEARED
                + READ
        );
        assert_eq!(
            paced_fill_budget("abc", 10, true, READ, CLEARED, FOCUS)
                - paced_fill_budget("abc", 10, true, READ, CLEARED, none),
            FOCUS
        );
        assert_eq!(
            paced_fill_budget("abc", 10, false, READ, CLEARED, none),
            FILL_STALL + FOCUS_WAIT + Duration::from_millis(300) + READ
        );
        assert_eq!(
            clear_budget(CLEARED, none),
            CLEARED + Duration::from_millis(CLEAR_RUNS * CLEAR_KEYS * IOS_DELETE_KEY_MS)
        );
        assert_eq!(
            clear_budget(CLEARED, FOCUS) - clear_budget(CLEARED, none),
            FOCUS
        );
        // what each was before the reads after the keys and the second
        // clear: a formula that keeps the old sum is red here
        let before = |keys: u64| FILL_STALL + FOCUS_WAIT + Duration::from_millis(keys * 100);
        assert!(paced_fill_budget("abc", 10, true, READ, CLEARED, none) > before(3 + CLEAR_KEYS));
        assert!(paced_fill_budget("abc", 10, false, READ, CLEARED, none) > before(3));
        assert!(clear_budget(CLEARED, none) > Duration::ZERO);
    }

    #[test]
    fn a_long_text_still_fits_the_runners_handler_limit() {
        let text = "x".repeat(2000);
        crate::route_limits::wait_for_request(
            "/fill",
            paced_fill_budget(&text, FILL_PACE, true, READ, CLEARED, FOCUS),
            false,
        )
        .expect("2000 characters at 10 a second fit");
    }

    #[test]
    fn the_runner_reads_the_pace_by_this_name() {
        let body = serde_json::to_value(Req {
            selector: &Selector::Focused {
                focused: smix_selector::True(true),
            },
            text: "a",
            clear_first: false,
            typing_frequency: FILL_PACE,
            bounds: &ReadBounds::OF_THE_TABLE,
        })
        .unwrap();
        // KeyboardRoute.decodeFill reads `typingFrequency`, 1...200
        assert_eq!(body["typingFrequency"], 10);
        assert_eq!(body["readIntervalMs"], TYPED_READ_REST_MS);
        assert_eq!(body["readBoundMs"], TYPED_READ_BOUND_MS);
        assert_eq!(body["clearBoundMs"], CLEAR_BOUND_MS);
    }
}
