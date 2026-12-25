//! A tap sent to the runner to resolve (`dispatch: daemonProxy`) looks for
//! its target until its bound, by the rule every tap keeps: a "not found"
//! ends the look only when the call that gave it began at or after the
//! bound. Each call tells the runner what is left of the bound.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use smix_driver::poll::EARLY_PAUSE;
use smix_driver::{HttpRunnerClient, SimctlDriver, TapMode};
use smix_error::FailureCode;
use smix_selector::{Modifiers, Pattern, Selector};

use crate::plain_runner::{Answer, Asked, runner_that};

const OURS: &str = env!("CARGO_PKG_VERSION");
/// Not a whole number of pauses: a look at the bound comes only from a pause
/// cut to what was left.
const BOUND: Duration = Duration::from_millis(450);
/// How often a tap is made again to see what only a run without a long wait
/// for a processor shows.
const TRIES: usize = 20;

fn ios(port: u16) -> SimctlDriver {
    SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
}

fn email() -> Selector {
    Selector::Text {
        text: Pattern::text("Email"),
        modifiers: Modifiers::default(),
    }
}

fn not_found() -> Answer {
    Answer::new("404 Not Found", r#"{"ok":false,"error":"not_found"}"#)
}

/// A runner that answers `/tap` with what `tap` makes of how many came
/// before, and notes when each `/tap` arrived.
fn runner(
    tap: impl Fn(usize) -> Answer + Send + Sync + 'static,
) -> (u16, Asked, Arc<Mutex<Vec<Instant>>>) {
    let arrived = Arc::new(Mutex::new(Vec::new()));
    let noted = Arc::clone(&arrived);
    let (port, asked) = runner_that(move |path, _, earlier| match path {
        "/tap" => {
            noted.lock().expect("arrivals").push(Instant::now());
            tap(earlier)
        }
        "/health" => Answer::new(
            "200 OK",
            format!(r#"{{"ok":true,"runnerVersion":"{OURS}","uptimeMs":12}}"#),
        ),
        _ => Answer::new("404 Not Found", ""),
    });
    (port, asked, arrived)
}

/// The `lookBoundMs` of every `/tap` body, in order.
fn bounds_sent(asked: &Asked) -> Vec<u64> {
    let asked = asked.lock().expect("log");
    asked
        .iter()
        .filter(|(p, _)| p == "/tap")
        .map(|(_, body)| body["lookBoundMs"].as_u64().expect("a lookBoundMs"))
        .collect()
}

fn ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).expect("small")
}

/// What was left of `bound` when a call arrived, `after` the tap began: the
/// call was made before that, so it cannot have been told less.
fn left_on_arrival(bound: Duration, after: Duration) -> u64 {
    ms(bound.saturating_sub(after))
}

/// Whether the first call, which arrived `after` the tap began, was told the
/// whole bound but for the time it took to make.
fn a_whole_bound(bound: Duration, sent: u64, after: Duration) -> bool {
    (left_on_arrival(bound, after)..=ms(bound)).contains(&sent)
}

async fn tap(port: u16, bound: Duration) -> smix_selector_resolver::failure::ExpectationFailure {
    ios(port)
        .tap_with_mode(&email(), TapMode::DaemonProxySynthesize, None, bound)
        .await
        .expect_err("the target is never there")
}

/// What one tap at a target that is never there showed.
#[derive(Debug, Default)]
struct Seen {
    /// The last call came sooner after the one before it than a whole pause.
    cut: bool,
    /// One call, and no more, was told that nothing was left.
    ended: bool,
    /// The tap gave up sooner after its last call than a whole pause.
    at_once: bool,
}

/// One tap, held to what is so however long its threads wait for a processor.
async fn a_tap_until(bound: Duration) -> Seen {
    let (port, asked, arrived) = runner(|_| not_found());
    let began = Instant::now();
    let failure = tap(port, bound).await;
    let took = began.elapsed();
    assert_eq!(failure.code, FailureCode::ElementNotFound);
    let sent = bounds_sent(&asked);
    let arrived = arrived.lock().expect("arrivals");
    assert_eq!(arrived.len(), sent.len());
    let after: Vec<Duration> = arrived.iter().map(|at| *at - began).collect();
    assert!(
        a_whole_bound(bound, sent[0], after[0]),
        "{sent:?} at {after:?}"
    );
    for i in 1..sent.len() {
        assert!(
            sent[i] >= left_on_arrival(bound, after[i]),
            "call {i} was told less than was left: {sent:?} at {after:?}"
        );
        // made a whole pause after the call before it had arrived, or at the
        // bound, where a pause is cut and nothing is left
        let at_least = ms(after[i - 1] - after[0] + EARLY_PAUSE);
        assert!(
            sent[i] <= sent[0].saturating_sub(at_least),
            "call {i} was told more than was left: {sent:?} at {after:?}"
        );
    }
    let last = sent.len() - 1;
    assert_eq!(sent[last], 0, "the last call began at the bound");
    assert!(after[last] >= bound, "the last call at {:?}", after[last]);
    Seen {
        cut: last > 0 && after[last] - after[last - 1] < EARLY_PAUSE,
        ended: sent.iter().filter(|left| **left == 0).count() == 1,
        at_once: took - after[last] < EARLY_PAUSE,
    }
}

/// How soon a tap does what it does next is seen in a run whose threads were
/// not kept waiting. A tap that pauses in full before its last call, looks
/// once more after it or waits before it gives up never shows the one it
/// breaks, so a run that shows each is enough.
#[tokio::test]
async fn a_target_not_found_is_looked_for_until_the_bound_and_told_what_is_left() {
    let mut seen = Seen::default();
    for more in (0..).step_by(7).take(TRIES) {
        // another bound each time: a delay that is the same in every run
        // does not leave the same rest before the last call
        let now = a_tap_until(BOUND + Duration::from_millis(more)).await;
        seen.cut |= now.cut;
        seen.ended |= now.ended;
        seen.at_once |= now.at_once;
        if seen.cut && seen.ended && seen.at_once {
            return;
        }
    }
    panic!("not seen in {TRIES} taps: {seen:?}");
}

#[tokio::test]
async fn a_runner_without_the_route_is_asked_once() {
    let (port, asked, arrived) = runner(|_| Answer::new("404 Not Found", ""));
    let began = Instant::now();
    let failure = tap(port, BOUND).await;
    assert_eq!(failure.code, FailureCode::DriverError);
    let sent = bounds_sent(&asked);
    assert_eq!(sent.len(), 1, "{sent:?}");
    let first = arrived.lock().expect("arrivals")[0] - began;
    assert!(
        a_whole_bound(BOUND, sent[0], first),
        "{sent:?} at {first:?}"
    );
}

#[tokio::test]
async fn a_call_begun_before_the_bound_that_answers_after_it_is_followed_by_one_more() {
    // the first call begins at once and is answered 200 ms past the bound
    let (port, asked, arrived) = runner(|earlier| match earlier {
        0 => not_found().held_for(BOUND + Duration::from_millis(200)),
        _ => not_found(),
    });
    let began = Instant::now();
    let failure = tap(port, BOUND).await;
    assert_eq!(failure.code, FailureCode::ElementNotFound);
    let sent = bounds_sent(&asked);
    if sent == [0] {
        // the first call itself was held up past the bound, and was the last
        return;
    }
    assert_eq!(sent.len(), 2, "{sent:?}");
    let first = arrived.lock().expect("arrivals")[0] - began;
    assert!(
        a_whole_bound(BOUND, sent[0], first),
        "{sent:?} at {first:?}"
    );
    assert_eq!(sent[1], 0, "the second call began past the bound");
}

/// A bound whose wait the runner would cut off is refused before anything
/// is sent, and refused at once: what is left of it fits a moment later,
/// and sending it then would spend the start of the bound asking nothing.
#[tokio::test]
async fn a_bound_longer_than_the_runner_runs_a_request_sends_nothing() {
    use smix_runner_client::route_limits::{IOS_TAP_LOOK_PAST_BOUND_MS, SERVER_HANDLER_TIMEOUT_MS};
    // the client waits past the bound for the look past it, a margin and
    // more: this bound's wait outlasts the runner's limit, and what is left
    // of it fits within a minute
    let bound = Duration::from_millis(
        SERVER_HANDLER_TIMEOUT_MS - IOS_TAP_LOOK_PAST_BOUND_MS - 15_000 + 300,
    );
    let mut at_once = false;
    for _ in 0..TRIES {
        let (port, asked, _) = runner(|_| Answer::new("400 Bad Request", r#"{"ok":false}"#));
        let began = Instant::now();
        let failure = tap(port, bound).await;
        assert_eq!(failure.code, FailureCode::DriverError);
        assert_eq!(bounds_sent(&asked), Vec::<u64>::new());
        at_once = began.elapsed() < EARLY_PAUSE;
        if at_once {
            break;
        }
    }
    assert!(at_once, "refused late in each of {TRIES} taps");
}

/// Only an answer that says no touch was sent is followed by another try,
/// and only a target that was looked for is said not to be there.
#[tokio::test]
async fn a_tap_that_may_have_gone_in_is_sent_once() {
    let failed =
        |status, error: &str| Answer::new(status, format!(r#"{{"ok":false,"error":"{error}"}}"#));
    let table = [
        (
            "a touch that failed",
            failed("409 Conflict", "touch_failed"),
            true,
        ),
        (
            "a handler cut off",
            failed("500 Internal Server Error", "timeout"),
            true,
        ),
        (
            "an answer that never came",
            failed("200 OK", "").hangs_up(),
            true,
        ),
        (
            "a look that failed",
            failed("503 Service Unavailable", "look_failed"),
            false,
        ),
    ];
    let mut checked = 0;
    for (what, answer, once) in table {
        // the element is gone by the time it is asked for again
        let (port, asked, _) = runner(move |earlier| {
            if earlier == 0 || !once {
                answer.clone()
            } else {
                not_found()
            }
        });
        let failure = tap(port, BOUND).await;
        assert_ne!(failure.code, FailureCode::ElementNotFound, "{what}");
        assert_eq!(failure.untouched, None, "{what}");
        assert_eq!(failure.unread_looks.is_none(), once, "{what}");
        assert_eq!(bounds_sent(&asked).len() == 1, once, "{what}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}
