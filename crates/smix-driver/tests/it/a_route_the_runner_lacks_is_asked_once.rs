//! A runner that says it has no such route says so again however often it
//! is asked: a wait, a read of the tree and a tap by selector each end on
//! the first such answer, after one read of `/health`.

use std::time::{Duration, Instant};

use smix_driver::{HttpRunnerClient, SimctlDriver, TapMode};
use smix_error::FailureCode;
use smix_selector::{Modifiers, Pattern, Selector};

use crate::plain_runner::{Answer, Asked, runner};

const OURS: &str = env!("CARGO_PKG_VERSION");

/// Every poll here runs for five seconds when it does not end early.
const FAR_BELOW_THE_TIMEOUT: Duration = Duration::from_millis(2500);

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

fn android_health() -> Answer {
    Answer::new(
        "200 OK",
        format!(
            r#"{{"ok":true,"status":"ok","runner":"smix-android-runner","version":"{OURS}","runnerVersion":"{OURS}"}}"#
        ),
    )
}

fn apple_health() -> Answer {
    Answer::new(
        "200 OK",
        format!(r#"{{"ok":true,"runnerVersion":"{OURS}","uptimeMs":12}}"#),
    )
}

fn android_no_such_route(route: &str) -> Answer {
    Answer::new(
        "501 Not Implemented",
        format!(r#"{{"error":"not_implemented","route":"{route}","method":"POST"}}"#),
    )
}

/// An app showing one label, `Email`.
fn tree_with_email() -> Answer {
    let node = |raw: &str, label: Option<&str>, bounds: [f64; 4], children: serde_json::Value| {
        serde_json::json!({
            "rawType": raw, "label": label, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": bounds[0], "y": bounds[1], "w": bounds[2], "h": bounds[3]},
            "children": children
        })
    };
    let email = node(
        "staticText",
        Some("Email"),
        [20.0, 100.0, 200.0, 40.0],
        serde_json::json!([]),
    );
    let app = node(
        "application",
        None,
        [0.0, 0.0, 400.0, 800.0],
        serde_json::json!([email]),
    );
    Answer::new("200 OK", app.to_string())
}

fn times(asked: &Asked, path: &str) -> usize {
    let asked = asked.lock().expect("log");
    asked.iter().filter(|(p, _)| p == path).count()
}

#[tokio::test]
async fn a_wait_ends_on_the_first_answer_that_the_live_look_has_no_route() {
    let (port, asked) = runner(
        &[("/tree", tree_with_email()), ("/health", android_health())],
        android_no_such_route("/find"),
    );
    let began = Instant::now();
    let failure = ios(port)
        .wait_for(&email(), Duration::from_secs(5), None)
        .await
        .expect_err("the runner has no `/find`");
    let took = began.elapsed();
    assert_eq!(failure.code, FailureCode::DriverError);
    let hint = failure.hint.as_deref().expect("a hint");
    assert!(
        hint.contains("has no `/find` route") && hint.contains("`smix-android-runner`"),
        "{hint}"
    );
    assert_eq!(times(&asked, "/find"), 1, "the absent route, once");
    assert_eq!(times(&asked, "/health"), 1, "`/health`, once");
    assert!(took < FAR_BELOW_THE_TIMEOUT, "took {took:?}");
}

#[tokio::test]
async fn a_wait_for_what_is_not_on_screen_still_looks_again() {
    let (port, asked) = runner(
        &[("/tree", tree_with_email()), ("/health", apple_health())],
        Answer::new("200 OK", r#"{"found":false}"#),
    );
    let failure = ios(port)
        .wait_for(&email(), Duration::from_millis(900), None)
        .await
        .expect_err("it is never on screen");
    assert_eq!(failure.code, FailureCode::Timeout);
    assert!(times(&asked, "/find") > 1, "one look only");
    assert_eq!(times(&asked, "/health"), 0);
}

#[tokio::test]
async fn a_read_of_the_tree_ends_on_the_first_answer_that_there_is_no_tree_route() {
    let (port, asked) = runner(
        &[("/health", apple_health())],
        Answer::new("404 Not Found", ""),
    );
    let began = Instant::now();
    let failure = ios(port)
        .find_one(&email(), None)
        .await
        .expect_err("the runner has no `/tree`");
    let took = began.elapsed();
    assert_eq!(failure.code, FailureCode::DriverError);
    let hint = failure.hint.as_deref().expect("a hint");
    assert!(hint.contains("has no `/tree` route"), "{hint}");
    assert_eq!(times(&asked, "/tree"), 1, "the absent route, once");
    assert_eq!(times(&asked, "/health"), 1, "`/health`, once");
    assert!(took < FAR_BELOW_THE_TIMEOUT, "took {took:?}");
}

#[tokio::test(start_paused = true)]
async fn a_read_of_the_tree_that_failed_otherwise_is_still_tried_again() {
    crate::time_runs_faster::time_runs_faster();
    let (port, asked) = runner(
        &[("/health", apple_health())],
        Answer::new(
            "500 Internal Server Error",
            r#"{"ok":false,"error":"internal_error"}"#,
        ),
    );
    ios(port)
        .find_one(&email(), None)
        .await
        .expect_err("the tree never reads");
    assert!(times(&asked, "/tree") > 1, "one read only");
    assert_eq!(times(&asked, "/health"), 0);
}

#[tokio::test]
async fn a_tap_by_selector_ends_on_the_first_answer_that_there_is_no_tap_route() {
    let mut checked = 0;
    for no_route in [
        Answer::new("404 Not Found", ""),
        android_no_such_route("/tap"),
    ] {
        let (port, asked) = runner(&[("/health", apple_health())], no_route);
        let began = Instant::now();
        let failure = ios(port)
            .tap_with_mode(
                &email(),
                TapMode::DaemonProxySynthesize,
                None,
                smix_driver::TargetLook::usual(),
            )
            .await
            .expect_err("the runner has no `/tap`");
        let took = began.elapsed();
        assert_eq!(failure.code, FailureCode::DriverError);
        let hint = failure.hint.as_deref().expect("a hint");
        assert!(hint.contains("has no `/tap` route"), "{hint}");
        assert_eq!(times(&asked, "/tap"), 1, "the absent route, once");
        assert_eq!(times(&asked, "/health"), 1, "`/health`, once");
        assert!(took < FAR_BELOW_THE_TIMEOUT, "took {took:?}");
        checked += 1;
    }
    assert_eq!(checked, 2);
}

#[tokio::test(start_paused = true)]
async fn a_tap_by_selector_on_what_is_not_found_yet_is_still_tried_again() {
    crate::time_runs_faster::time_runs_faster();
    let (port, asked) = runner(
        &[("/health", apple_health())],
        Answer::new("404 Not Found", r#"{"ok":false,"error":"not_found"}"#),
    );
    let failure = ios(port)
        .tap_with_mode(
            &email(),
            TapMode::DaemonProxySynthesize,
            None,
            smix_driver::TargetLook::usual(),
        )
        .await
        .expect_err("it is never found");
    assert_eq!(failure.code, FailureCode::ElementNotFound);
    assert!(times(&asked, "/tap") > 1, "one try only");
    assert_eq!(times(&asked, "/health"), 0);
}
