//! A tap sent to the runner to resolve (`dispatch: daemonProxy`) looks for
//! its target until its bound, by the rule every tap keeps: a "not found"
//! ends the look only when the call that gave it began at or after the
//! bound. Each call tells the runner what is left of the bound.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use smix_driver::{HttpRunnerClient, SimctlDriver, TapMode};
use smix_error::FailureCode;
use smix_selector::{Modifiers, Pattern, Selector};

use crate::plain_runner::{Answer, Asked, runner_that};

const OURS: &str = env!("CARGO_PKG_VERSION");
/// Not a whole number of pauses: a look at the bound comes only from a pause
/// cut to what was left.
const BOUND: Duration = Duration::from_millis(450);
/// Room for one call to a runner on this machine, and less than a pause.
const ONE_CALL: Duration = Duration::from_millis(60);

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

/// The bound sent by a call made as the tap began: the clock has moved
/// by less than a millisecond or two, and what is sent is whole milliseconds.
fn a_whole_bound(sent: u64) -> bool {
    let bound = u64::try_from(BOUND.as_millis()).expect("small");
    (bound - 10..=bound).contains(&sent)
}

async fn tap(port: u16, bound: Duration) -> smix_selector_resolver::failure::ExpectationFailure {
    ios(port)
        .tap_with_mode(&email(), TapMode::DaemonProxySynthesize, None, bound)
        .await
        .expect_err("the target is never there")
}

#[tokio::test]
async fn a_target_not_found_is_looked_for_until_the_bound_and_told_what_is_left() {
    let (port, asked, arrived) = runner(|_| not_found());
    let began = Instant::now();
    let failure = tap(port, BOUND).await;
    let took = began.elapsed();
    assert_eq!(failure.code, FailureCode::ElementNotFound);
    let sent = bounds_sent(&asked);
    assert!(sent.len() > 1, "one call only: {sent:?}");
    assert!(took >= BOUND, "gave up after {took:?}");
    assert!(took < BOUND + ONE_CALL, "went on for {took:?}");
    let arrived = arrived.lock().expect("arrivals");
    assert_eq!(arrived.len(), sent.len());
    // the pause before it was cut to what was left
    let last = arrived.last().expect("a call").duration_since(began);
    assert!(
        last >= BOUND && last < BOUND + ONE_CALL,
        "the last call arrived at {last:?}"
    );
    let mut checked = 0;
    for (at, sent) in arrived.iter().zip(&sent) {
        let left = BOUND.saturating_sub(at.duration_since(began));
        let left = u64::try_from(left.as_millis()).expect("small");
        assert!(
            sent.abs_diff(left) <= 30,
            "sent {sent} ms when {left} ms were left"
        );
        checked += 1;
    }
    assert_eq!(checked, arrived.len());
    assert_eq!(sent.last(), Some(&0), "the last call began at the bound");
}

#[tokio::test]
async fn a_runner_without_the_route_is_asked_once() {
    let (port, asked, _) = runner(|_| Answer::new("404 Not Found", ""));
    let failure = tap(port, BOUND).await;
    assert_eq!(failure.code, FailureCode::DriverError);
    let sent = bounds_sent(&asked);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(a_whole_bound(sent[0]), "{sent:?}");
}

#[tokio::test]
async fn a_call_begun_before_the_bound_that_answers_after_it_is_followed_by_one_more() {
    // the first call begins at once and is answered 200 ms past the bound
    let (port, asked, _) = runner(|earlier| match earlier {
        0 => not_found().held_for(BOUND + Duration::from_millis(200)),
        _ => not_found(),
    });
    let failure = tap(port, BOUND).await;
    assert_eq!(failure.code, FailureCode::ElementNotFound);
    let sent = bounds_sent(&asked);
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(a_whole_bound(sent[0]), "{sent:?}");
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
    let (port, asked, _) = runner(|_| Answer::new("400 Bad Request", r#"{"ok":false}"#));
    let began = Instant::now();
    let failure = tap(port, bound).await;
    assert_eq!(failure.code, FailureCode::DriverError);
    assert_eq!(bounds_sent(&asked), Vec::<u64>::new());
    assert!(began.elapsed() < BOUND, "took {:?}", began.elapsed());
}
