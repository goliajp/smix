//! Tap, then one frame, in that order and only once.
//!
//! The consumer this came from was verifying a control bar that appears
//! on tap and hides itself three seconds later. Every way of getting
//! evidence they tried cost them more than three seconds, so they
//! changed the app to hold the bar for a minute and made a diagnostic
//! build to photograph it.
//!
//! Measured on this machine, the wire is not where those seconds went:
//! a tap is 336 ms and a frame from the runner is 88 ms. What a combined
//! call saves is the turn between two tool calls — and, on a simulator,
//! the 237 ms difference between asking the runner for the frame and
//! asking device tooling for it.
//!
//! So the assertions here are about order, count, and provenance rather
//! than about speed: a frame taken before the tap, or a second frame
//! taken after the first, is evidence of the wrong moment.

use smix_driver::SimctlDriver;
use smix_runner_client::HttpRunnerClient;
use smix_screen::{A11yNode, Rect};
use smix_sdk::App;
use smix_selector::{Modifiers, Selector};
use smix_simctl::SimctlClient;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FRAME: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR-and-then-some";

/// What a current runner answers a tap with: the touch went in, and what
/// it was delivered to. A runner that reports nothing now fails the step,
/// so a stand-in has to say what a real one says.
pub(crate) fn landed_on_submit() -> serde_json::Value {
    serde_json::json!({
        "ok": true,
        "chain": [{
            "identifier": "fixture-submit",
            "label": "",
            "frame": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0}
        }]
    })
}

pub(crate) fn node(
    raw_type: &str,
    identifier: Option<&str>,
    bounds: Rect,
    children: Vec<A11yNode>,
) -> A11yNode {
    A11yNode {
        visible_bounds: None,
        touch_bounds: None,
        drawing_order: None,
        takes_touches: None,
        hittable: None,
        window: None,
        unreadable_windows: None,
        unreadable_application_windows: None,
        window_frame: None,
        raw_type: raw_type.into(),
        element_type_raw: 1,
        role: None,
        identifier: identifier.map(String::from),
        label: None,
        title: None,
        placeholder_value: None,
        value: None,
        text: None,
        bounds,
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children,
    }
}

pub(crate) fn tree_with_submit() -> A11yNode {
    node(
        "application",
        None,
        Rect {
            x: 0.0,
            y: 0.0,
            w: 390.0,
            h: 844.0,
        },
        vec![node(
            "button",
            Some("fixture-submit"),
            Rect {
                x: 10.0,
                y: 20.0,
                w: 100.0,
                h: 40.0,
            },
            vec![],
        )],
    )
}

pub(crate) fn submit() -> Selector {
    Selector::Id {
        id: "fixture-submit".to_string(),
        modifiers: Modifiers::default(),
    }
}

/// A runner that answers the routes this needs, and remembers the order
/// it was asked in.
async fn runner_server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tree_with_submit()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/session/open"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "sessionId": "S1", "activatedOnce": true
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/tap-at-norm-coord"))
        .respond_with(ResponseTemplate::new(200).set_body_json(landed_on_submit()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/screenshot"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(FRAME)
                .insert_header("Content-Type", "image/png"),
        )
        .mount(&server)
        .await;
    server
}

async fn driven(server: &MockServer) -> App {
    let runner = HttpRunnerClient::with_base(server.uri());
    let mut app = App::new(SimctlDriver::new(runner), SimctlClient::new());
    app.open_session_in_place("com.example.app", true)
        .await
        .expect("the stub answers /session/open");
    app
}

/// The paths the runner was asked for, in order.
async fn asked(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .expect("wiremock records requests")
        .iter()
        .map(|r| r.url.path().to_string())
        .collect()
}

#[tokio::test]
async fn the_frame_is_taken_after_the_tap() {
    let server = runner_server().await;
    let app = driven(&server).await;
    app.tap_then_capture(&submit(), smix_sdk::TargetLook::usual())
        .await
        .expect("the stub answers every route this needs");
    let served = asked(&server).await;
    let tapped = served
        .iter()
        .position(|p| p == "/tap-at-norm-coord")
        .unwrap_or_else(|| panic!("nothing tapped: {served:?}"));
    let shot = served
        .iter()
        .position(|p| p == "/screenshot")
        .unwrap_or_else(|| panic!("no frame taken: {served:?}"));
    assert!(
        shot > tapped,
        "the frame was taken before the tap, so it is a picture of the \
         screen this call was supposed to change: {served:?}"
    );
}

#[tokio::test]
async fn exactly_one_frame_is_taken() {
    let server = runner_server().await;
    let app = driven(&server).await;
    app.tap_then_capture(&submit(), smix_sdk::TargetLook::usual())
        .await
        .expect("the stub answers every route this needs");
    let served = asked(&server).await;
    assert_eq!(
        served.iter().filter(|p| *p == "/screenshot").count(),
        1,
        "a retry loop turns one piece of evidence into a series, and on a \
         UI that hides itself the second frame has nothing in it: {served:?}"
    );
}

#[tokio::test]
async fn the_bytes_are_the_frame_and_the_route_is_named() {
    let server = runner_server().await;
    let app = driven(&server).await;
    let (_outcome, captured) = app
        .tap_then_capture(&submit(), smix_sdk::TargetLook::usual())
        .await
        .expect("the stub answers every route this needs");
    assert_eq!(captured.png, FRAME, "the frame has to survive the trip");
    assert_eq!(
        captured.via, "runner",
        "on iOS the frame comes from the process that tapped, and the \
         call says so rather than leaving it to be assumed"
    );
}

#[tokio::test]
async fn the_gap_is_the_gap_and_not_the_whole_call() {
    let server = runner_server().await;
    let app = driven(&server).await;
    let started = std::time::Instant::now();
    let (_outcome, captured) = app
        .tap_then_capture(&submit(), smix_sdk::TargetLook::usual())
        .await
        .expect("the stub answers every route this needs");
    let whole = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    assert!(
        captured.gap_ms <= whole,
        "gap_ms ({}) is not smaller than the whole call ({whole} ms), so it \
         is measuring something else — the number exists to say how late \
         the frame is, not how long the call took",
        captured.gap_ms
    );
}

// The Android half, which had no frame from the hand that tapped.
//
// `smix tap --then-screenshot` answered `501 not_implemented` on
// Android for as long as the flag existed: the runner served no
// `/screenshot`, and the CLI asked it anyway. The SDK's own path
// quietly took a different route — device tooling — so the same call
// had two behaviours and the consumer met the one that fails.

/// A runner that answers what an Android tap-then-frame needs.
async fn android_runner_server(shot: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tree_with_submit()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/tap-at-norm-coord"))
        .respond_with(ResponseTemplate::new(200).set_body_json(landed_on_submit()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/screenshot"))
        .respond_with(shot)
        .mount(&server)
        .await;
    // A tap waits for its target to stop moving, and an Android tree is in
    // pixels: the host asks how many make a point.
    Mock::given(method("GET"))
        .and(path("/display"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "width": 1080, "height": 2340, "pixelsPerPoint": 2.75
        })))
        .mount(&server)
        .await;
    server
}

fn android_app(server: &MockServer) -> App {
    // The device-control half is the simulator's on purpose: it has no
    // udid here, so any call into device tooling fails loudly. This
    // test is about the frame coming from the runner, and a silent
    // change of hands would otherwise read as a pass.
    App::new_with(
        Box::new(smix_driver::AndroidDriver::new(
            HttpRunnerClient::with_base(server.uri()),
        )),
        Box::new(smix_sdk::AndroidDeviceControl::new()),
    )
}

#[tokio::test]
async fn android_takes_the_frame_from_the_runner_that_tapped() {
    let server = android_runner_server(
        ResponseTemplate::new(200)
            .set_body_bytes(FRAME)
            .insert_header("Content-Type", "image/png"),
    )
    .await;
    let app = android_app(&server);
    let (_outcome, captured) = app
        .tap_then_capture(&submit(), smix_sdk::TargetLook::usual())
        .await
        .expect("the stub answers every route this needs");
    assert_eq!(captured.png, FRAME, "the frame has to survive the trip");
    assert_eq!(
        captured.via, "runner",
        "both platforms photograph with the hand that tapped; two hands \
         for one call is how one of them went untested"
    );
}

#[tokio::test]
async fn a_runner_without_the_route_says_what_to_do_about_it() {
    // What a runner older than the route answers, verbatim from
    // emulator-5554 running 10.1.0 on 2026-09-23.
    let server = android_runner_server(ResponseTemplate::new(501).set_body_json(
        serde_json::json!({ "error": "not_implemented", "route": "/screenshot", "method": "GET" }),
    ))
    .await;
    let app = android_app(&server);
    let failed = app
        .tap_then_capture(&submit(), smix_sdk::TargetLook::usual())
        .await
        .expect_err("a runner that cannot take the frame has not taken it");
    let said = failed.to_prompt();
    let hint = failed.hint.as_deref().unwrap_or_default();
    assert!(
        hint.ends_with(smix_driver::bring_up::REPLACE_RUNNER_ANDROID),
        "a runner that predates the route is fixed by bringing it up \
         again, and the failure is the only place that can say so: {said}"
    );
    // whose it is comes from the one translation of a runner error
    assert_eq!(failed.cause, smix_sdk::Cause::Smix, "{said}");
}
