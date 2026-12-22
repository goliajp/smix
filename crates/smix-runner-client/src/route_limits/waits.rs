//! The host's wait for a route, worked out from the table.

use std::time::Duration;

use super::{
    ANDROID_LOOK_MS, ANDROID_TAP_AFTER_POLL_MS, IOS_TAP_LOOK_PAST_BOUND_MS, Longest, PER_TOUCH_MS,
    ROUTES, Req, Route, SCROLL_INTO_VIEW_MS, SCROLL_SETTLE_MS, SERVER_HANDLER_TIMEOUT_MS,
    XCUI_APP_CALL_MS, XCUI_STALL_MS,
};
use crate::REQUEST_TIMEOUT;
use crate::input_text::ANSWER_MARGIN;

fn route(path: &str) -> Option<&'static Route> {
    ROUTES.iter().find(|r| r.path == path)
}

/// The longer of the two runners' fixed waits for `path`, with the
/// activation an iOS handler may make first. `None` when the request sets
/// the wait, or the path is not a runner route.
fn fixed_longest(path: &str, activates: bool) -> Option<Duration> {
    let r = route(path)?;
    if r.ios == Some(Req) || r.android == Some(Req) {
        return None;
    }
    longest_with(r, Duration::ZERO, activates)
}

/// The longer of the two runners' waits for `r`, a wait the request sets
/// taken as `from_request`.
pub(super) fn longest_with(r: &Route, from_request: Duration, activates: bool) -> Option<Duration> {
    let own = |l: Longest| match l {
        Longest::Ms(n) => Duration::from_millis(n),
        Longest::FromRequest => from_request,
    };
    let ios = r
        .ios
        .map(|l| own(l).saturating_add(ios_extra(r, activates)));
    let android = r.android.map(|l| own(l).saturating_add(android_extra(r)));
    ios.into_iter().chain(android).max()
}

/// The Android runner's longest wait for `path` as it states it: its own
/// waits and one look past each poll. `None` when the request sets it or
/// Android has no such route.
pub fn android_longest(path: &str) -> Option<Duration> {
    let r = route(path)?;
    match r.android? {
        Longest::Ms(n) => Some(Duration::from_millis(n) + android_extra(r)),
        Longest::FromRequest => None,
    }
}

/// What the Android side adds to its own waits: one look past each poll.
fn android_extra(r: &Route) -> Duration {
    Duration::from_millis(ANDROID_LOOK_MS.saturating_mul(r.android_looks))
}

/// What the iOS side adds to its own waits: an activation first when the
/// host asks for one, and one automation stall.
fn ios_extra(r: &Route, activates: bool) -> Duration {
    let mut extra = Duration::ZERO;
    if activates && r.ios_resolves_app {
        extra += Duration::from_millis(XCUI_APP_CALL_MS);
    }
    if r.ios_queries_xcui {
        extra += Duration::from_millis(XCUI_STALL_MS);
    }
    extra
}

/// How long the host waits for `path`, when the route's own waits are
/// fixed. `None` when the request sets them: the caller passes its own
/// wait from [`wait_for_request`].
pub fn route_wait(path: &str, activates: bool) -> Option<Duration> {
    fixed_longest(path, activates).map(|d| d + ANSWER_MARGIN)
}

/// The host's wait for a route whose longest wait the request sets:
/// `from_request` is that, worked out from the request's own fields.
///
/// A request whose wait would reach the iOS server's handler limit is
/// refused rather than sent: the server would answer 500 in the handler's
/// place before the host stopped waiting, and that answer names neither
/// the request's length nor the limit. The host cannot tell which runner
/// it is talking to, so the limit holds for both.
pub fn wait_for_request(
    path: &str,
    from_request: Duration,
    activates: bool,
) -> Result<Duration, crate::RunnerTransportError> {
    let longest = route(path)
        .and_then(|r| longest_with(r, from_request, activates))
        .unwrap_or(from_request);
    let wait = longest.saturating_add(ANSWER_MARGIN);
    let limit = Duration::from_millis(SERVER_HANDLER_TIMEOUT_MS);
    if wait >= limit {
        return Err(crate::RunnerTransportError::OutlastsTheRunner {
            endpoint: path.to_string(),
            wait,
            limit,
        });
    }
    Ok(wait)
}

/// A burst's longest wait: `times` touches `interval_ms` apart, each held
/// `hold_ms`, on the slower runner (Android adds a 0.5 s idle wait).
pub fn burst_longest(times: u32, interval_ms: u32, hold_ms: u32) -> Duration {
    let times = u64::from(times.max(1));
    let span = (times - 1)
        .saturating_mul(u64::from(interval_ms))
        .saturating_add(times.saturating_mul(u64::from(hold_ms) + PER_TOUCH_MS));
    Duration::from_millis(span.saturating_add(500))
}

/// A tap's longest wait: its look, and how far that can go past its bound.
pub fn tap_longest(look_bound: Duration) -> Duration {
    look_bound.saturating_add(Duration::from_millis(IOS_TAP_LOOK_PAST_BOUND_MS))
}

/// A tap by id's longest wait: its look, then on the slower runner what
/// comes after the bound.
///
/// On iOS each look is followed by a try to touch what it took, and a found
/// element that no touch reaches is looked for again. Past the bound that is
/// the try of the look begun just before it, a last look and try, and one
/// more of each when XCUITest raised out of that one: three looks and three
/// tries. Counted from the code with one scroll view on the screen, a look
/// asks XCUITest up to three times (buttons exist, anything exists, all the
/// matches) and a try seven times (hittable; hittable, the element's frame,
/// the scroll views, the view exists and its frame before any swipe;
/// hittable after), each further scroll view adding two to every try. The
/// swipes take at most `SCROLL_INTO_VIEW_MS` over the whole request, their
/// questions included, plus the swipe begun before it ran out (about 543 ms,
/// an eighth of 4341) and the hittable after it. Then the settle, whose last
/// snapshot can begin just before its 2 s are up, the snapshot of the
/// element, two questions for the layout, and the touch. At 1072 ms a
/// question on a loaded machine that is (9 + 21 + 1 + 1 + 1 + 2) * 1072 +
/// 2 * 100 + 8682 + 543 + 2100, about 49 s and the touch: more than the iOS
/// figure below (looks, swipes and settle only) and than
/// `ANDROID_TAP_AFTER_POLL_MS`, which the maximum takes. `wait_for_request`
/// adds `XCUI_STALL_MS` (36 s) and `ANSWER_MARGIN` (15 s) on top, 75 s past
/// the bound in all: that leaves 26 s for the touch and further scroll
/// views (6.4 s each), so not a screen with five more of them.
pub fn tap_by_id_longest(look_bound: Duration) -> Duration {
    let ios = IOS_TAP_LOOK_PAST_BOUND_MS + SCROLL_INTO_VIEW_MS + SCROLL_SETTLE_MS;
    look_bound.saturating_add(Duration::from_millis(ios.max(ANDROID_TAP_AFTER_POLL_MS)))
}

/// The plain wait, for a route with nothing of its own.
pub fn plain_wait() -> Duration {
    REQUEST_TIMEOUT
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Duration = Duration::from_millis(700);

    #[test]
    fn a_tap_by_id_is_waited_for_through_its_look_and_what_follows_it() {
        // the ios figure is its looks, swipes and settle, 3416 + 8682 + 2000
        // ms; its worst case with the questions of the looks and tries (about
        // 49 s and the touch with one scroll view, see `tap_by_id_longest`)
        // passes android's 24075 and is covered by the stall and the margin
        // added on top
        assert_eq!(
            IOS_TAP_LOOK_PAST_BOUND_MS + SCROLL_INTO_VIEW_MS + SCROLL_SETTLE_MS,
            14_098
        );
        let after = Duration::from_millis(ANDROID_TAP_AFTER_POLL_MS);
        let stall = Duration::from_millis(XCUI_STALL_MS);
        let wait = |activates| {
            wait_for_request("/tap-by-id", tap_by_id_longest(LOOK), activates).expect("fits")
        };
        assert_eq!(wait(false), LOOK + after + stall + ANSWER_MARGIN);
        assert_eq!(
            wait(true) - wait(false),
            Duration::from_millis(XCUI_APP_CALL_MS)
        );
    }

    #[test]
    fn the_android_tail_of_a_tap_by_id_is_inside_the_wait() {
        let android = LOOK + Duration::from_millis(ANDROID_TAP_AFTER_POLL_MS + ANDROID_LOOK_MS);
        let wait = wait_for_request("/tap-by-id", tap_by_id_longest(LOOK), false).expect("fits");
        assert!(wait >= android + ANSWER_MARGIN, "{wait:?}");
    }

    #[test]
    fn a_tap_is_waited_for_through_its_look_what_goes_past_it_and_one_stall() {
        let stall = Duration::from_millis(XCUI_STALL_MS);
        assert_eq!(
            wait_for_request("/tap", tap_longest(LOOK), false).expect("fits"),
            LOOK + Duration::from_millis(IOS_TAP_LOOK_PAST_BOUND_MS) + stall + ANSWER_MARGIN
        );
    }
}
