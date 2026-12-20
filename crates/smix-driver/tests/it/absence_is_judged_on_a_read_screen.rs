//! An absence is answered only about a screen that held the app.
//!
//! Right after a launch an Android tree can hold the status bar alone; a
//! selector misses on it whether or not the element is on screen. A look
//! on such a tree is not an answer: the wait looks again, and ends
//! `SCREEN_NOT_READ` when the screen was still not read at its bound.

use std::time::Duration;

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, absence};
use smix_error::FailureCode;
use smix_selector::Selector;

use super::plain_runner::{Answer, Asked, runner};

fn node(
    raw: &str,
    extra: serde_json::Value,
    children: Vec<serde_json::Value>,
) -> serde_json::Value {
    let mut n = serde_json::json!({
        "rawType": raw,
        "bounds": {"x": 0, "y": 0, "w": 1080, "h": 2400},
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "children": children,
    });
    for (k, v) in extra.as_object().expect("an object") {
        n[k] = v.clone();
    }
    n
}

fn window(kind: &str, package: &str, children: Vec<serde_json::Value>) -> serde_json::Value {
    node(
        "android.widget.FrameLayout",
        serde_json::json!({"window": {"kind": kind, "package": package, "focused": kind == "application"}}),
        children,
    )
}

fn stack(windows: Vec<serde_json::Value>) -> String {
    node(
        "android.view.WindowRoot",
        serde_json::json!({"unreadableWindows": 0}),
        windows,
    )
    .to_string()
}

/// The status bar alone: what a tree read just after a launch held.
fn status_bar_only() -> String {
    stack(vec![window("system", "com.android.systemui", vec![])])
}

fn the_app(with_input: bool) -> String {
    let input = node(
        "android.widget.EditText",
        serde_json::json!({"identifier": "compose_input", "bounds": {"x": 0, "y": 300, "w": 1080, "h": 120}}),
        vec![],
    );
    stack(vec![
        window("system", "com.android.systemui", vec![]),
        window(
            "application",
            "dev.smix.fixture",
            if with_input { vec![input] } else { vec![] },
        ),
    ])
}

fn input() -> Selector {
    Selector::Id {
        id: "compose_input".into(),
        modifiers: Default::default(),
    }
}

fn trees(answers: &[String]) -> (AndroidDriver, Asked) {
    let listed: Vec<(&str, Answer)> = answers
        .iter()
        .map(|t| ("/tree", Answer::new("200 OK", t.clone())))
        .collect();
    let (port, asked) = runner(&listed, Answer::new("404 Not Found", r#"{"ok":false}"#));
    (AndroidDriver::new(HttpRunnerClient::new(port)), asked)
}

fn tree_requests(asked: &Asked) -> usize {
    asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(p, _)| p == "/tree")
        .count()
}

#[tokio::test]
async fn a_screen_without_the_app_is_looked_at_again() {
    let (driver, asked) = trees(&[status_bar_only(), the_app(false)]);
    let gone = absence::wait(&driver, &input(), Duration::from_secs(2))
        .await
        .expect("gone once the app's window was read");
    assert_eq!(tree_requests(&asked), 2);
    assert_eq!(gone.unread_looks, 1);
    assert_eq!(gone.application_windows, Some(1));
    assert!(gone.first_read_look);
}

#[tokio::test]
async fn a_screen_never_read_is_no_answer() {
    let (driver, asked) = trees(&[status_bar_only()]);
    let e = absence::wait(&driver, &input(), Duration::from_millis(400))
        .await
        .expect_err("an absence was judged on a screen without the app");
    assert_eq!(e.code, FailureCode::ScreenNotRead, "{}", e.message);
    assert!(
        e.message
            .contains("no application window to read, only com.android.systemui (system)"),
        "{}",
        e.message
    );
    let looks = tree_requests(&asked);
    assert!(looks >= 2, "looked {looks} times");
    assert_eq!(e.unread_looks, Some(u32::try_from(looks).expect("few")));
    assert!(!e.windows.is_empty(), "the failure carries the screen");
    // the wait-for-not-visible of the trait decides it the same way
    let e = driver
        .wait_for_not_visible(&input(), Duration::ZERO)
        .await
        .expect_err("the trait's wait judged it absent");
    assert_eq!(e.code, FailureCode::ScreenNotRead);
}

#[tokio::test]
async fn a_read_screen_without_the_target_costs_one_request() {
    let (driver, asked) = trees(&[the_app(false)]);
    let gone = absence::wait(&driver, &input(), Duration::from_secs(2))
        .await
        .expect("gone");
    assert_eq!(tree_requests(&asked), 1);
    assert_eq!(gone.unread_looks, 0);
    assert_eq!(gone.application_windows, Some(1));
}

#[tokio::test]
async fn the_code_follows_the_last_look() {
    let (driver, _) = trees(&[the_app(true), status_bar_only()]);
    let e = absence::wait(&driver, &input(), Duration::from_millis(400))
        .await
        .expect_err("judged absent");
    assert_eq!(e.code, FailureCode::ScreenNotRead, "{}", e.message);
    let (driver, _) = trees(&[status_bar_only(), the_app(true)]);
    let e = absence::wait(&driver, &input(), Duration::from_millis(400))
        .await
        .expect_err("judged absent");
    assert_eq!(e.code, FailureCode::AssertionFailed, "{}", e.message);
    assert_eq!(e.unread_looks, Some(1));
}

#[tokio::test]
async fn now_answers_at_the_first_read_look() {
    let (driver, asked) = trees(&[status_bar_only(), the_app(true)]);
    let absent = absence::now(&driver, &input()).await.expect("answered");
    assert!(!absent);
    assert_eq!(tree_requests(&asked), 2);

    let (driver, asked) = trees(&[status_bar_only()]);
    let began = std::time::Instant::now();
    let e = absence::now(&driver, &input())
        .await
        .expect_err("an unread screen answered");
    assert_eq!(e.code, FailureCode::ScreenNotRead);
    let took = began.elapsed();
    assert!(took >= Duration::from_secs(3), "gave up after {took:?}");
    assert!(took < Duration::from_secs(6), "kept looking for {took:?}");
    assert!(tree_requests(&asked) > 2);
}

#[test]
fn a_chain_is_seen_by_any_layer_and_unread_by_any_tree_layer() {
    let read = || absence::Look::NotSeen {
        application_windows: Some(1),
    };
    let tree: smix_screen::A11yNode = serde_json::from_str(&status_bar_only()).expect("tree");
    let unread = || absence::Look::missing_from(&tree);
    assert!(matches!(unread(), absence::Look::Unread(_)));
    assert_eq!(
        absence::chain([unread(), absence::Look::Seen]),
        absence::Look::Seen
    );
    assert!(matches!(
        absence::chain([read(), unread()]),
        absence::Look::Unread(_)
    ));
    assert_eq!(
        absence::chain([read(), absence::Look::from_found(false)]),
        read()
    );
}
