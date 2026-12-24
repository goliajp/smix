//! How long each runner route may take, and so how long the host waits.
//!
//! The host used to wait 15 s for every route. Some routes' own waits add
//! up to more than that — a `/back` on iOS tries five strategies with up to
//! 20.5 s of settling between them, and a relaunch is two XCUITest calls
//! that each wait up to 30 s — so on a slow device the host gave up while
//! the runner was still working and reported a step that "may have acted".
//! Each route's longest wait is written here, once; the host's wait is that
//! plus `ANSWER_MARGIN` (15 s). Each runner states the same number beside the
//! route (`// LONGEST WAIT:`), and `runner-waits-fit-the-host` holds the
//! three against each other.
//!
//! A number counts the waits the runner's own code sets — polls, settles,
//! budgets, timeouts — and the platform calls that come with a stated
//! bound. A single XCUITest or UiAutomator query has none; the margin is
//! there for the ones in flight when the route's own waits run out.

use std::time::Duration;

/// `XCUIApplication.activate()` / `launch()` / `terminate()` each wait for
/// the app up to about 30 s before XCUITest gives up on its own.
pub const XCUI_APP_CALL_MS: u64 = 30_000;

/// One stall of the iOS automation, once per route that queries it. On a
/// GitHub macOS runner one XCUITest existence check inside `/fill` took
/// 17.9 s (t = 17.27 s to 35.18 s in the runner's log) while the queries
/// after it took 0.2 s; doubled for load, as the other rates here are.
/// Counted once per route, not per query: the stall was one event, and the
/// same step's other queries ran at their usual speed.
pub const XCUI_STALL_MS: u64 = 36_000;

/// One look on the Android runner — a read of the windows, a focus query —
/// that began before its poll's budget ran out and finished after it.
/// Measured on emulator-5554: a full tree read at load 11.5 took at most
/// 178 ms over 60 reads (2026-09-29); one read of every window on a loaded
/// emulator took about 2 s (the measurement the runner's `Poll` records).
/// Doubled from the slow one, as the other rates here are. Counted once
/// per poll a route can reach: each poll's last look is the one that can
/// run past it.
pub const ANDROID_LOOK_MS: u64 = 4_000;

/// How long the Android runner waits for a focused field, and how long a
/// focus seen outside what a fill tapped is given to arrive in it
/// (`RouteLimits.FOCUS_SETTLE_MS`).
pub const ANDROID_FOCUS_SETTLE_MS: u64 = 6_000;

/// One run of `/clear-text`'s delete keys; the run stops there
/// (`RouteLimits.DELETE_KEYS_MS`).
pub const ANDROID_DELETE_KEYS_MS: u64 = 2_500;

/// The keys of a clear by keys: a down and an up of each of two, each held
/// until the keyboard has answered it or 2.5 s have passed
/// (`RouteLimits.CLEAR_KEYS_MS`). Only the first clear goes by keys.
pub const ANDROID_CLEAR_KEYS_MS: u64 = 4 * 2_500;

/// How long a cleared field is read for, sent as `clearBoundMs`
/// (`RouteLimits.CLEAR_BOUND_MAX_MS`, the most the runner takes).
pub const CLEAR_BOUND_MS: u64 = 2_000;

/// A clear and its one repeat (`RouteLimits.CLEAR_RUNS`).
pub const CLEAR_RUNS: u64 = 2;

/// How long a field is read for after the keys, sent as `readBoundMs`.
pub const TYPED_READ_BOUND_MS: u64 = 3_000;

/// The pause between two reads of a field, sent as `readIntervalMs`; both
/// runners refuse a value outside 1 to 1000.
pub const TYPED_READ_REST_MS: u64 = 100;

/// One delete key on iOS: the runner sends them at 200 a second.
pub const IOS_DELETE_KEY_MS: u64 = 5;

/// `/clear-text`'s own waits on Android: the focus, the keys of the
/// first clear, two runs of delete keys and the reads of the cleared field.
pub const CLEAR_TEXT_OWN_MS: u64 = ANDROID_FOCUS_SETTLE_MS
    + ANDROID_CLEAR_KEYS_MS
    + CLEAR_RUNS * ANDROID_DELETE_KEYS_MS
    + CLEAR_BOUND_MS;

/// How long the iOS runner's HTTP server lets any handler run before it
/// answers 500 in the handler's place. It is not a second clock: the host
/// decides how long to wait, and this only has to outlast every such wait.
/// The Swift side states it as `handlerTimeoutSeconds`.
pub const SERVER_HANDLER_TIMEOUT_MS: u64 = 600_000;

/// One synthesized touch: 0.28 s measured on a simulator, doubled for load.
pub const PER_TOUCH_MS: u64 = 600;

/// The runners' gap between a burst's touches when the request names none
/// (`TouchTimeline.defaultIntervalMs`, `TapBurst.INTERVAL_MS`).
pub const BURST_INTERVAL_MS: u32 = 80;

/// The iOS runner's hold per touch when the request names none
/// (`TouchTimeline.defaultHoldMs`).
pub const BURST_HOLD_MS: u32 = 50;

/// How long `/tap-by-id` on iOS goes on starting swipes to bring an
/// element into view: twice the 4341 ms eight rounds of swipes took on an
/// iOS simulator. The iOS runner stops by the same number (`limitMs`).
pub const SCROLL_INTO_VIEW_MS: u64 = 2 * 4_341;

/// How long iOS waits for those swipes to come to rest.
pub const SCROLL_SETTLE_MS: u64 = 2_000;

/// How far past its bound an iOS tap can still be looking. The looks are
/// 0.1 s apart, and a look begun just before the bound is followed by one
/// more; when XCUITest raises out of that last one, one more again: three
/// looks and two pauses. One look took at most 29 ms on an idle iOS
/// simulator with a small tree; a loaded machine or a big screen takes far
/// longer, and the shortest `waitForExistence`, 1072 ms on a Settings row
/// whose element was already there, stands for one look on a loaded machine. Too short a number gives up
/// on a runner that still answers, after a tap that may have landed; too
/// long a one only waits longer when the tap fails. This counts the looks
/// only: a `/tap-by-id` also tries to touch what each look takes, and is
/// held to `IOS_TAP_BY_ID_PAST_BOUND_MS`.
pub const IOS_TAP_LOOK_PAST_BOUND_MS: u64 = 3 * 1_072 + 2 * 100;

/// How long past its bound an iOS `/tap-by-id` goes on before it presses:
/// its looks, the swipes into view and their settle. Its looks, tries,
/// scroll steps and the reads before the press each ask XCUITest, and
/// counted from the code their sum on a loaded machine has no small upper
/// end, so the runner cuts there: it reads the time left between every two
/// asks (the four reads of the layout before the press count as one) and
/// directly before the press, and past it presses nothing and
/// answers what its last read look saw. The iOS runner's
/// `PastBound.pastBoundMs` is this number.
pub const IOS_TAP_BY_ID_PAST_BOUND_MS: u64 =
    IOS_TAP_LOOK_PAST_BOUND_MS + SCROLL_INTO_VIEW_MS + SCROLL_SETTLE_MS;

/// The room the host's wait keeps for the press of an iOS `/tap-by-id`
/// beyond `IOS_TAP_BY_ID_PAST_BOUND_MS`. The press is one call to the XCTest
/// daemon with no limit the runner can read, and once sent it is never cut;
/// one stall of the automation stands for it.
pub const IOS_TAP_BY_ID_PRESS_ROOM_MS: u64 = XCUI_STALL_MS;

/// What `/tap-by-id` on Android adds to its look on a screen that never goes
/// idle: the 2 s idle waits of the last two looks, a 75 ms pause between
/// them, and UiAutomator's 10 s idle wait in the touch lookup and again in
/// its click (`RouteLimits.tapById`, which adds the one look past the poll).
pub const ANDROID_TAP_AFTER_POLL_MS: u64 = 24_075;

// the runners' wait for a request naming no bound (an older host); for runner-waits-fit-the-host

/// How long `/tap` on iOS looks when the request names no bound.
pub const TAP_LOOK_WITHOUT_A_BOUND: Duration = Duration::from_secs(3);

/// How long `/tap-by-id` looks when the request names no bound: 2 s for a
/// button and 3 s for any element on iOS, less on Android.
pub const TAP_BY_ID_LOOK_WITHOUT_A_BOUND: Duration = Duration::from_secs(2 + 3);

/// The longest look a tap by id is sent with, whether or not the host
/// activates the app: a longer one is refused as outlasting the runner. The
/// SDKs bring what is left of a caller's timeout down to it; they carry it
/// as a generated constant.
pub const TAP_BY_ID_LOOK_BOUND_MAX_MS: u64 = 494_924;

/// How long after a launch read reaches the iOS runner it is answered at the
/// latest, whatever other clients ask of XCUITest
/// (`AppLaunchedRoute.answerWithinMs`).
pub const APP_LAUNCHED_MS: u64 = 7_000;

/// How a route's longest wait is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Longest {
    /// A fixed number of milliseconds on this platform.
    Ms(u64),
    /// Set by the request: a typing budget, a dismissal budget, a burst's
    /// length. The method that builds the request works it out.
    FromRequest,
}

/// One route on either runner. `None` where that runner has no such route.
///
/// Non-exhaustive: the table is this crate's, and a field added to it is
/// not a change a caller should have to follow.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Route {
    pub path: &'static str,
    pub ios: Option<Longest>,
    pub android: Option<Longest>,
    /// The iOS handler resolves the target app first, which under
    /// `App-Activate: true` may call `activate()` (at most once per 5 s).
    pub ios_resolves_app: bool,
    /// The iOS handler queries XCUITest and waits for the answer, so one
    /// stall ([`XCUI_STALL_MS`]) is added to it.
    pub ios_queries_xcui: bool,
    /// How many polls the Android handler can reach; each adds one
    /// [`ANDROID_LOOK_MS`] to its waits.
    pub android_looks: u64,
}

use Longest::{FromRequest as Req, Ms};

const fn r(
    path: &'static str,
    ios: Option<Longest>,
    android: Option<Longest>,
    ios_resolves_app: bool,
) -> Route {
    Route {
        path,
        ios,
        android,
        ios_resolves_app,
        ios_queries_xcui: ios.is_some()
            && !BOOKKEEPING.contains_path(path)
            && !ANSWERS_THROUGH_A_STALL.contains_path(path),
        android_looks: 0,
    }
}

impl Route {
    /// The Android handler can reach `n` polls.
    const fn looks(mut self, n: u64) -> Route {
        self.android_looks = n;
        self
    }
}

/// iOS routes that answer from the runner's own state and touch no
/// XCUITest query.
struct Paths(&'static [&'static str]);

impl Paths {
    const fn contains_path(&self, path: &str) -> bool {
        let mut i = 0;
        while i < self.0.len() {
            if const_eq(self.0[i], path) {
                return true;
            }
            i += 1;
        }
        false
    }
}

const fn const_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const BOOKKEEPING: Paths = Paths(&[
    "/health",
    "/record/start",
    "/record/stop",
    "/record/poll",
    "/diagnostic/dump",
    "/shutdown",
    "/session/close",
    "/session/close-all",
    "/session/list",
]);

/// iOS routes that query XCUITest and answer at their own bound whatever
/// holds it, so a stall adds nothing to them.
const ANSWERS_THROUGH_A_STALL: Paths = Paths(&["/app/launched"]);

const NONE: Option<Longest> = None;
const fn ms(n: u64) -> Option<Longest> {
    Some(Ms(n))
}
const REQ: Option<Longest> = Some(Req);

/// Every route either runner serves. Sources are the handlers' own waits;
/// the runners carry the same numbers beside each route.
pub const ROUTES: &[Route] = &[
    r("/health", ms(0), ms(0), false),
    r("/display", NONE, ms(0), false),
    r("/accessibility", ms(0), ms(0), false),
    r("/windows", NONE, ms(0), false),
    r("/coordinate-space", ms(0), NONE, true),
    // Android: the screenshot pacer's longest hold (circuit open, 3 s).
    r("/screenshot", ms(0), ms(3_000), false),
    // iOS: the all-windows walk's 8 s budget.
    r("/tree", ms(8_000), ms(0), true),
    r("/probe", NONE, ms(0), false),
    r("/probe/tree", NONE, ms(0), false),
    r("/find", ms(0), NONE, true),
    r("/hittable", ms(0), NONE, true),
    // Android: the screenshot pacer (3 s) and the recogniser latch (5 s).
    r("/find-text-by-ocr", ms(0), ms(8_000), true),
    // iOS: the system-popup walk's 11 s budget.
    r("/system-popups", ms(11_000), ms(0), true),
    r("/system-popup-action", ms(0), ms(500), true),
    // iOS: lookBoundMs and what a look can go past it (`tap_longest`).
    r("/tap", REQ, NONE, true),
    // Both: lookBoundMs, then what follows the finding of the element
    // (`tap_by_id_longest`). Android: one look past its poll.
    r("/tap-by-id", REQ, REQ, true).looks(1),
    r("/tap-at-norm-coord", REQ, REQ, true),
    r("/double-tap-at-norm-coord", NONE, ms(650), false),
    r("/long-press-at-norm-coord", NONE, REQ, false),
    r("/swipe-at-norm-coord", ms(0), ms(500), true),
    r("/swipe-once", ms(0), ms(500), true),
    r("/scroll-screen", ms(0), ms(500), true),
    r("/pinch-at-norm-coord", REQ, REQ, true),
    r("/drag-at-norm-coord", REQ, REQ, true),
    // Android: a drag's events 16 ms apart, then a 0.5 s idle wait.
    r("/mouse-at-norm-coord", NONE, ms(800), false),
    // Android: 2 s for the resized window to read back at its new bounds.
    r("/window-size", NONE, ms(2_000), false).looks(1),
    // Android: two reads, the display's size and the app's task, within
    // the route's 2 s.
    r("/window-bounds", NONE, ms(2_000), false),
    r("/press-key", ms(0), ms(500), false),
    // Android: a 0.5 s idle wait after the key.
    r("/press-key-combo", NONE, ms(500), false),
    r("/keyboard-state", ms(0), NONE, true),
    // iOS: five navigation settles of 2 s, two synthesis waits of 5 s and
    // one fixed 0.5 s settle. Android: up to 1.5 s for a still screen
    // before the key, then the 2 s back settle.
    r("/back", ms(20_500), ms(3_500), true).looks(2),
    r("/hide-keyboard", REQ, ms(2_500), true).looks(1),
    // Android: the focus wait, the chunks' read-backs and the reads after
    // the keys.
    r("/input-text", REQ, REQ, false).looks(3),
    // iOS: one automation stall, every key at the request's pace, the
    // clear's bound and the read's bound.
    r("/fill", REQ, NONE, true),
    // iOS: the focus bound, two runs of delete keys and the clear's bound.
    r("/clear", REQ, NONE, true),
    // Android: the focus wait, the keys of the first clear, two runs of
    // delete keys, the reads of the cleared field, and one look past each of its two polls.
    r("/clear-text", NONE, ms(CLEAR_TEXT_OWN_MS), false).looks(2),
    // iOS: activate(). Android: 0.5 s idle wait and 3 s for the package to
    // come to the front.
    r("/foreground", ms(XCUI_APP_CALL_MS), ms(3_500), false).looks(1),
    // iOS: 3 s of reads for the orientation asked. Android: 0.8 s idle wait, 3 s for the
    // rotation to arrive, 0.5 s for it to stay and, when it does not,
    // 2 s to read why. Two looks: a look begun past the 3 s may be the
    // first to read the rotation, and one more reads whether it stayed.
    r("/set-orientation", ms(3_000), ms(6_300), true).looks(2),
    // iOS only, Android has no crown: XCTest's 5.3 s for any turn, and the turn itself.
    r("/rotate-crown", REQ, NONE, true),
    // Android: the in-app WebView bridge's connect (5 s) and read (6 s).
    r("/webview-eval", NONE, ms(11_000), false),
    r("/record/start", ms(0), ms(0), false),
    r("/record/stop", ms(0), ms(0), false),
    r("/record/poll", ms(0), ms(0), false),
    r("/diagnostic/dump", ms(0), NONE, false),
    r("/shutdown", ms(0), NONE, false),
    // iOS: terminate() then launch().
    r("/soft-cycle", ms(2 * XCUI_APP_CALL_MS), NONE, false),
    r("/session/open", ms(XCUI_APP_CALL_MS), ms(500), false),
    // iOS: 5 s for the app to be in front and 2 s for the state read after
    // it, the time in line behind another client's request included.
    r("/app/launched", ms(APP_LAUNCHED_MS), NONE, false),
    r("/session/close", ms(0), ms(0), false),
    r("/session/close-all", ms(0), ms(0), false),
    r("/session/list", ms(0), ms(0), false),
    r(
        "/session/renew-activation",
        ms(XCUI_APP_CALL_MS),
        ms(500),
        false,
    ),
    r("/session/launch-app", ms(XCUI_APP_CALL_MS), ms(500), false),
    r(
        "/session/terminate-app",
        ms(XCUI_APP_CALL_MS),
        ms(500),
        false,
    ),
    r(
        "/session/relaunch-app",
        ms(2 * XCUI_APP_CALL_MS),
        ms(500),
        false,
    ),
    // Registered only when a resolver is handed to the server; the runner
    // hands none.
    r("/select/resolve", ms(0), NONE, true),
    r("/select/resolve-count", ms(0), NONE, true),
    r("/select/resolve-labels", ms(0), NONE, true),
];

mod waits;
#[cfg(test)]
use waits::longest_with;
pub use waits::{
    android_longest, burst_longest, plain_wait, route_wait, tap_by_id_longest, tap_longest,
    wait_for_request,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_text::ANSWER_MARGIN;

    #[test]
    fn a_route_with_no_waits_keeps_the_plain_wait() {
        assert_eq!(route_wait("/health", false), Some(plain_wait()));
    }

    #[test]
    fn a_back_on_ios_is_waited_for_past_its_settles() {
        let wait = route_wait("/back", false).expect("fixed");
        assert!(
            wait >= Duration::from_millis(20_500) + ANSWER_MARGIN,
            "{wait:?}"
        );
        assert!(wait > plain_wait());
    }

    #[test]
    fn a_relaunch_is_waited_for_through_both_app_calls() {
        let wait = route_wait("/session/relaunch-app", false).expect("fixed");
        assert!(wait >= Duration::from_millis(60_000), "{wait:?}");
    }

    #[test]
    fn activation_is_added_only_where_ios_resolves_the_app() {
        let tree = route_wait("/tree", true).unwrap() - route_wait("/tree", false).unwrap();
        assert_eq!(tree, Duration::from_millis(XCUI_APP_CALL_MS));
        let list = route_wait("/session/list", true).unwrap()
            - route_wait("/session/list", false).unwrap();
        assert_eq!(list, Duration::ZERO);
    }

    #[test]
    fn a_route_the_request_sets_has_no_fixed_wait() {
        assert_eq!(route_wait("/input-text", false), None);
        assert_eq!(route_wait("/clear", false), None);
        assert_eq!(route_wait("/tap-at-norm-coord", false), None);
    }

    #[test]
    fn a_burst_is_waited_for_touch_by_touch() {
        let ten = burst_longest(10, 200, 50);
        assert_eq!(
            ten,
            Duration::from_millis(9 * 200 + 10 * (50 + PER_TOUCH_MS) + 500)
        );
        assert!(burst_longest(1, 80, 50) < ten);
    }

    #[test]
    fn a_fill_on_ios_is_waited_for_through_one_automation_stall() {
        // the CI run: one existence check inside /fill took 17.9 s
        let wait = wait_for_request(
            "/fill",
            crate::paced_fill_budget(
                "",
                200,
                false,
                Duration::from_millis(TYPED_READ_BOUND_MS),
                Duration::from_millis(CLEAR_BOUND_MS),
                Duration::ZERO,
            ),
            false,
        )
        .expect("fits");
        assert!(
            wait > Duration::from_millis(17_900) + ANSWER_MARGIN,
            "{wait:?}"
        );
    }

    #[test]
    fn bookkeeping_routes_add_no_stall() {
        assert_eq!(route_wait("/session/list", false), Some(plain_wait()));
        assert_eq!(route_wait("/health", true), Some(plain_wait()));
    }

    #[test]
    fn the_ios_server_outlasts_every_wait_the_host_makes() {
        let server = Duration::from_millis(SERVER_HANDLER_TIMEOUT_MS);
        for r in ROUTES {
            if let Some(wait) = route_wait(r.path, true) {
                assert!(wait < server, "{}: the host waits {wait:?}", r.path);
            }
        }
        let dismiss = wait_for_request(
            "/hide-keyboard",
            crate::hide_keyboard::HIDE_KEYBOARD_BUDGET,
            true,
        )
        .expect("a dismissal fits");
        assert!(dismiss < server, "{dismiss:?}");
        let burst = wait_for_request("/tap-at-norm-coord", burst_longest(20, 1_000, 500), true)
            .expect("twenty taps a second apart fit");
        assert!(burst < server, "{burst:?}");
    }

    #[test]
    fn no_request_of_any_length_is_sent_with_a_wait_past_the_server() {
        // the SDKs' input_text puts the whole text in one request, so its
        // wait grows with the text; every length either fits or is refused
        let server = Duration::from_millis(SERVER_HANDLER_TIMEOUT_MS);
        let mut last_sent = 0;
        for n in [
            0usize, 1, 100, 1_000, 2_000, 2_136, 2_137, 3_000, 100_000, 10_000_000,
        ] {
            let text = "x".repeat(n);
            let bounds = &crate::paced_fill::ReadBounds::OF_THE_TABLE;
            match crate::input_text::timed(&text, bounds, Duration::ZERO) {
                Ok(sent) => {
                    let wait = sent.wait;
                    assert!(wait < server, "{n} characters: {wait:?}");
                    last_sent = n;
                }
                Err(e) => assert!(
                    matches!(e, crate::RunnerTransportError::OutlastsTheRunner { .. }),
                    "{n}: {e:?}"
                ),
            }
        }
        assert!(
            last_sent >= 2_000,
            "ordinary text must still be sent: {last_sent}"
        );
        for (times, interval) in [(1, 80), (10, 200), (100_000, 1_000), (u32::MAX, u32::MAX)] {
            if let Ok(wait) = wait_for_request(
                "/tap-at-norm-coord",
                burst_longest(times, interval, 50),
                true,
            ) {
                assert!(wait < server, "{times} taps: {wait:?}");
            }
        }
    }

    #[test]
    fn an_android_poll_is_waited_for_through_the_look_past_its_budget() {
        // /clear-text polls focus and the emptied field; each poll can begin
        // one last look just before its budget ends and finish a look later
        assert_eq!(
            android_longest("/clear-text"),
            Some(Duration::from_millis(
                CLEAR_TEXT_OWN_MS + 2 * ANDROID_LOOK_MS
            ))
        );
        assert_eq!(
            route_wait("/clear-text", false),
            Some(Duration::from_millis(CLEAR_TEXT_OWN_MS + 2 * ANDROID_LOOK_MS) + ANSWER_MARGIN)
        );
        assert_eq!(
            android_longest("/hide-keyboard"),
            Some(Duration::from_millis(2_500 + ANDROID_LOOK_MS))
        );
    }

    #[test]
    fn a_request_set_wait_on_android_adds_its_looks() {
        // the iOS side of /input-text is longer, so the Android side alone
        let android_only = r("/input-text", NONE, REQ, false).looks(3);
        let from_request = Duration::from_millis(1_000);
        assert_eq!(
            longest_with(&android_only, from_request, false),
            Some(from_request + Duration::from_millis(3 * ANDROID_LOOK_MS))
        );
        assert_eq!(android_longest("/input-text"), None);
    }

    #[test]
    fn the_pause_between_reads_is_one_both_runners_take() {
        // both runners refuse a readIntervalMs outside 1 to 1000: every fill
        // would be a 400
        assert!(
            (1..=1000).contains(&TYPED_READ_REST_MS),
            "{TYPED_READ_REST_MS}"
        );
    }

    #[test]
    fn the_longest_look_of_a_tap_by_id_is_the_longest_the_host_sends() {
        let most = Duration::from_millis(TAP_BY_ID_LOOK_BOUND_MAX_MS);
        let sent = |look: Duration, activates| {
            wait_for_request("/tap-by-id", tap_by_id_longest(look), activates)
        };
        for activates in [false, true] {
            assert!(sent(most, activates).is_ok(), "activates: {activates}");
        }
        let past = sent(most + Duration::from_millis(1), true);
        assert!(
            matches!(
                past,
                Err(crate::RunnerTransportError::OutlastsTheRunner { .. })
            ),
            "{past:?}"
        );
    }

    #[test]
    fn every_path_is_listed_once() {
        let mut seen = std::collections::HashSet::new();
        for r in ROUTES {
            assert!(seen.insert(r.path), "{} is listed twice", r.path);
            assert!(
                r.ios.is_some() || r.android.is_some(),
                "{} is on neither runner",
                r.path
            );
        }
    }
}
