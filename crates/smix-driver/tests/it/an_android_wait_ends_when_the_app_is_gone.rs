//! An Android wait gives up early when the app under test has no window
//! on screen: past the few seconds a notification or a returning app
//! needs, nothing is bringing it back, and the answer is
//! `APP_NOT_IN_FOREGROUND` rather than a not-found at the end of the
//! whole timeout.

use std::time::{Duration, Instant};

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient};
use smix_error::FailureCode;
use smix_selector::Selector;

use super::plain_runner::{Answer, Asked, runner};

const APP: &str = "jp.example.app";

/// The launcher in front and nothing of the app's anywhere.
fn launcher_in_front() -> String {
    let screen = serde_json::json!({"x": 0, "y": 0, "w": 1080, "h": 2340});
    serde_json::json!({
        "rawType": "hierarchy",
        "bounds": screen,
        "enabled": true,
        "selected": false,
        "hasFocus": false,
        "visible": true,
        "children": [{
            "rawType": "android.widget.FrameLayout",
            "bounds": screen,
            "enabled": true,
            "selected": false,
            "hasFocus": false,
            "visible": true,
            "window": {"package": "com.android.launcher", "kind": "application", "focused": true},
            "children": [{
                "rawType": "android.widget.TextView",
                "text": "Phone",
                "bounds": {"x": 100, "y": 2000, "w": 200, "h": 200},
                "enabled": true,
                "selected": false,
                "hasFocus": false,
                "visible": true
            }]
        }]
    })
    .to_string()
}

/// A runner with no probe in any app: `/tree` answers, every probe route
/// is not there.
fn runner_showing_the_launcher() -> (u16, Asked) {
    runner(
        &[("/tree", Answer::new("200 OK", launcher_in_front()))],
        Answer::new("404 Not Found", r#"{"ok":false}"#),
    )
}

#[tokio::test]
async fn a_wait_for_an_app_with_no_window_ends_before_its_timeout() {
    let (port, asked) = runner_showing_the_launcher();
    let driver = AndroidDriver::new(HttpRunnerClient::new(port).with_target_bundle_id(APP));
    let selector = Selector::Id {
        id: "btn_go".into(),
        modifiers: Default::default(),
    };
    let timeout = Duration::from_secs(10);

    let began = Instant::now();
    let e = driver
        .wait_for(&selector, timeout, None)
        .await
        .expect_err("an element on no screen was found");
    let took = began.elapsed();

    assert!(
        asked.lock().expect("log").iter().any(|(p, _)| p == "/tree"),
        "the wait never read the screen"
    );
    assert_eq!(
        e.code,
        FailureCode::AppNotInForeground,
        "a wait whose app had no window on screen kept looking until {:?}: {}",
        took,
        e.message
    );
    assert!(
        e.message.contains(APP) && e.message.contains("com.android.launcher"),
        "the failure does not name the app and what is in front: {}",
        e.message
    );
    assert!(
        took < Duration::from_secs(8),
        "gave up after {took:?}, not a few seconds after the app was seen gone"
    );
}
