//! Each act that looks for its target before it acts takes how long to
//! look, as `App::tap` does: told a short bound, it gives up at that bound
//! rather than at the usual one, and sends no action: none of the routes
//! the act itself would send, on the platform the test drives.

use crate::plain_runner::{Answer, Asked, runner};
use crate::switch_injection::RecordingDevice;
use crate::tap_then_capture::{submit, tree_with_submit};
use smix_sdk::{
    App, ExpectationFailure, FailureCode, HttpRunnerClient, SimctlDriver, SwipeDirection, TapMode,
    TargetLook,
};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const UDID: &str = "00000000-0000-4000-8000-000000000057";
const SHORT: Duration = Duration::from_millis(300);

type Acted<'a> = Pin<Box<dyn Future<Output = Result<(), ExpectationFailure>> + 'a>>;

fn json(v: serde_json::Value) -> Answer {
    Answer::new("200 OK", v.to_string())
}

/// An iOS runner whose screen never holds the target, an app on it, and
/// what the app asked of its device backend.
fn ios_without_the_target() -> (Asked, Arc<Mutex<Vec<String>>>, App) {
    let mut tree = tree_with_submit();
    tree.children.clear();
    let tree = Answer::new("200 OK", serde_json::to_string(&tree).expect("a tree"));
    let not_found = Answer::new("404 Not Found", r#"{"error":"not_found"}"#);
    let (port, asked) = runner(
        &[("/tree", tree), ("/tap", not_found)],
        json(serde_json::json!({"ok": true})),
    );
    let mut client = HttpRunnerClient::new(port);
    client.set_session_id("test-session");
    let (device, calls) = RecordingDevice::new();
    let app = App::new_with(Box::new(SimctlDriver::new(client)), Box::new(device)).with_udid(UDID);
    (asked, calls, app)
}

/// An Android runner whose screen never holds the target, and an app on it.
fn android_without_the_target() -> (Asked, App) {
    let whole = serde_json::json!({ "x": 0, "y": 0, "w": 1080, "h": 2340 });
    let node = |raw: &str| {
        serde_json::json!({
            "rawType": raw, "bounds": whole, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
        })
    };
    let mut window = node("android.widget.FrameLayout");
    window["window"] =
        serde_json::json!({ "package": "jp.example.app", "kind": "application", "focused": true });
    let mut root = node("hierarchy");
    root["children"] = serde_json::json!([window]);
    let display = serde_json::json!({ "width": 1080, "height": 2340, "pixelsPerPoint": 2.625 });
    let (port, asked) = runner(
        &[("/display", json(display)), ("/tree", json(root))],
        Answer::new("404 Not Found", ""),
    );
    let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    let app = App::new_with(
        Box::new(smix_driver::AndroidDriver::new(client)),
        Box::new(smix_sdk::AndroidDeviceControl::new()),
    );
    (asked, app)
}

/// `act` told [`SHORT`] fails as not found at that bound, well before the
/// usual one, having asked `looked` and none of `acted`.
async fn gives_up_at_the_short_bound(asked: &Asked, act: Acted<'_>, looked: &str, acted: &[&str]) {
    let began = Instant::now();
    let e = act.await.expect_err("the target is never on screen");
    let took = began.elapsed();
    assert_eq!(e.code, FailureCode::ElementNotFound, "{}", e.message);
    assert!(took >= SHORT, "gave up before its bound: {took:?}");
    assert!(
        took < TargetLook::usual() / 2,
        "looked for the usual bound, not the one it was told: {took:?}"
    );
    let paths: Vec<String> = asked
        .lock()
        .expect("log")
        .iter()
        .map(|(p, _)| p.clone())
        .collect();
    assert!(
        paths.iter().filter(|p| *p == looked).count() >= 2,
        "{paths:?}"
    );
    assert!(
        !paths.iter().any(|p| acted.contains(&p.as_str())),
        "{paths:?}"
    );
}

#[tokio::test]
async fn a_double_tap_told_a_short_bound_gives_up_at_it() {
    let (asked, _, app) = ios_without_the_target();
    let target = submit();
    let act = Box::pin(app.double_tap(&target, SHORT));
    // the iOS runner takes a double tap as two touches on its tap route
    let acted = ["/tap-at-norm-coord", "/double-tap-at-norm-coord"];
    gives_up_at_the_short_bound(&asked, act, "/tree", &acted).await;
}

#[tokio::test]
async fn a_double_tap_on_android_told_a_short_bound_gives_up_at_it() {
    let (asked, app) = android_without_the_target();
    let target = submit();
    let act = Box::pin(app.double_tap(&target, SHORT));
    let acted = ["/double-tap-at-norm-coord", "/tap-at-norm-coord"];
    gives_up_at_the_short_bound(&asked, act, "/tree", &acted).await;
}

#[tokio::test]
async fn a_tap_burst_told_a_short_bound_gives_up_at_it() {
    let (asked, _, app) = ios_without_the_target();
    let target = submit();
    let act = Box::pin(app.tap_burst(&target, 3, None, None, SHORT));
    gives_up_at_the_short_bound(&asked, act, "/tree", &["/tap-at-norm-coord"]).await;
}

#[tokio::test]
async fn a_long_press_capturing_told_a_short_bound_gives_up_at_it() {
    let (asked, _, app) = ios_without_the_target();
    let target = submit();
    let held = Duration::from_millis(100);
    let act = Box::pin(async {
        app.long_press_capturing(&target, held, SHORT)
            .await
            .map(drop)
    });
    // the iOS runner takes a long press as one held touch on its tap route
    let acted = ["/tap-at-norm-coord", "/long-press-at-norm-coord"];
    gives_up_at_the_short_bound(&asked, act, "/tree", &acted).await;
}

#[tokio::test]
async fn a_clear_told_a_short_bound_gives_up_at_it() {
    let (asked, _, app) = ios_without_the_target();
    let target = submit();
    let act = Box::pin(async { app.clear(&target, SHORT).await.map(drop) });
    // a named field is tapped for focus, then cleared
    let acted = ["/tap-at-norm-coord", "/clear"];
    gives_up_at_the_short_bound(&asked, act, "/tree", &acted).await;
}

#[tokio::test]
async fn a_set_text_told_a_short_bound_gives_up_at_it() {
    let (asked, app) = android_without_the_target();
    let target = submit();
    let act = Box::pin(async { app.set_text(&target, "typed", SHORT).await.map(drop) });
    // a named field is tapped for focus, then given its text
    let acted = ["/tap-at-norm-coord", "/input-text"];
    gives_up_at_the_short_bound(&asked, act, "/tree", &acted).await;
}

#[tokio::test]
async fn a_swipe_from_told_a_short_bound_gives_up_at_it() {
    let (asked, _, app) = ios_without_the_target();
    let target = submit();
    let act = Box::pin(app.swipe_from(SwipeDirection::Left, &target, SHORT));
    gives_up_at_the_short_bound(&asked, act, "/tree", &["/swipe-at-norm-coord"]).await;
}

#[tokio::test]
async fn a_copy_told_a_short_bound_gives_up_at_it() {
    let (asked, device, app) = ios_without_the_target();
    let target = submit();
    let act = Box::pin(app.copy_text_from(&target, SHORT));
    // the copy is written through the device backend, not the runner
    gives_up_at_the_short_bound(&asked, act, "/tree", &[]).await;
    let calls = device.lock().expect("calls").clone();
    assert!(
        !calls.iter().any(|c| c.starts_with("pasteboard_set")),
        "{calls:?}"
    );
}

#[tokio::test]
async fn a_tap_with_a_mode_told_a_short_bound_gives_up_at_it() {
    let (asked, _, app) = ios_without_the_target();
    let target = submit();
    let act = Box::pin(app.tap_with_mode(&target, TapMode::DaemonProxySynthesize, SHORT));
    // the runner looks for this target itself and answers not_found until
    // it is there, so the looks are the action's own requests
    let began = Instant::now();
    let e = act.await.expect_err("the target is never on screen");
    let took = began.elapsed();
    assert!(took >= SHORT, "gave up before its bound: {took:?}");
    assert!(took < TargetLook::usual() / 2, "{took:?}: {}", e.message);
    let paths: Vec<String> = asked
        .lock()
        .expect("log")
        .iter()
        .map(|(p, _)| p.clone())
        .collect();
    assert!(
        paths.iter().filter(|p| *p == "/tap").count() >= 2,
        "{paths:?}"
    );
}
