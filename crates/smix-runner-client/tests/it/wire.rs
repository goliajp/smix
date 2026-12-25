//! Wiremock-based wire-level integration tests for HttpRunnerClient.
//!
//! Verifies URL shape + query params + request body + response parsing
//! 1:1 with the TS runner-client. Not real-sim — real-sim binding lives
//! in c-final capstone alongside swift-bridge build verification.

use std::time::Duration;

use smix_input::{KeyName, SwipeDirection};
use smix_runner_client::{HttpRunnerClient, IncludeScope, TapMode};
use smix_screen::{A11yNode, Rect};
use smix_selector::{Modifiers, Pattern, Selector};
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::plain_runner::{Answer, runner};

fn text_sel(t: &str) -> Selector {
    Selector::Text {
        text: Pattern::text(t),
        modifiers: Modifiers::default(),
    }
}

fn minimal_tree() -> A11yNode {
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
        raw_type: "application".into(),
        element_type_raw: 1,
        role: None,
        identifier: None,
        label: None,
        title: None,
        placeholder_value: None,
        value: None,
        text: None,
        bounds: Rect {
            x: 0.0,
            y: 0.0,
            w: 390.0,
            h: 844.0,
        },
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children: vec![],
    }
}

// ---- health / ensure_reachable -----------------------------------------

#[tokio::test]
async fn health_returns_true_on_200() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    assert!(client.health().await);
}

#[tokio::test]
async fn ensure_reachable_memoizes_after_first_success() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1) // only ONE probe — memoized after success.
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    client.ensure_reachable().await.expect("first probe");
    client.ensure_reachable().await.expect("memoized no-op");
    client.ensure_reachable().await.expect("memoized no-op");
    // wiremock verifies .expect(1) on drop — implicit assertion.
}

// ---- get_tree -----------------------------------------------------------

#[tokio::test]
async fn get_tree_no_include_no_query_param() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(minimal_tree()))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let tree = client.get_tree(None).await.expect("tree");
    assert_eq!(tree.root.bounds.w, 390.0);
    // The wire boundary always says which reader answered. The runner does
    // not offer the probe's tree yet, so this is the accessibility one —
    // and saying so is the point: a caller that never sees the field is a
    // caller that will assume the better answer.
    assert_eq!(tree.source, smix_runner_client::TreeSource::Accessibility);
}

/// A caller who named no app still gets the tree the flow gets.
///
/// `smix tree`, `smix find`, `smix tap` — every CLI verb builds its
/// client without a bundle id, and the probe was asked only when one
/// was set. So the CLI read the accessibility tree while a flow beside
/// it read the semantics tree, on the same screen, and two e2e scripts
/// in this cycle had to bypass the CLI and curl `/probe/tree` to see
/// what the flow was seeing.
///
/// The runner is the side that can tell which app holds the focus, so
/// the question goes out without a name and comes back answered.
#[tokio::test]
async fn a_caller_who_named_no_app_is_still_offered_the_probes_tree() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/probe"))
        .and(NoQueryParam("app"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "present": true, "version": "10.2.0", "roots": 1, "quietMs": 40,
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/probe/tree"))
        .and(NoQueryParam("app"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "screen": [1080, 2400],
            "roots": [{
                "id": 1, "testTag": "compose_submit", "text": "Submit",
                "bounds": [0, 0, 1080, 200], "children": [],
            }],
        })))
        .mount(&server)
        .await;
    // The accessibility route answers too, so a client that never asks
    // the probe still completes — and fails on the verdict below rather
    // than on a mock that was not there.
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(minimal_tree()))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let tree = client.get_tree(None).await.expect("tree");
    assert_eq!(
        tree.source,
        smix_runner_client::TreeSource::Semantics,
        "the CLI read the accessibility tree while a flow on the same \
         screen read the semantics one"
    );
    server.verify().await;
}

/// The app a caller DID name is the app asked about.
///
/// The inference above must never reach a request that carries a name:
/// a flow names its app on every call, and a runner second-guessing it
/// would make the flow's tree depend on which window happened to hold
/// the focus mid-transition.
#[tokio::test]
async fn a_named_app_is_the_app_the_probe_is_asked_about() {
    let server = MockServer::start().await;
    // the probe's tree, and the runner's own probe question on `/tree`,
    // are both about the named app
    Mock::given(method("GET"))
        .and(path("/probe/tree"))
        .and(query_param("app", "com.example.app"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .and(header("App-Bundle-Id", "com.example.app"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("X-Smix-Probe", "absent")
                .set_body_json(minimal_tree()),
        )
        .expect(1)
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri()).with_target_bundle_id("com.example.app");
    let tree = client.get_tree(None).await.expect("tree");
    assert_eq!(tree.source, smix_runner_client::TreeSource::Accessibility);
    server.verify().await;
}

/// An iOS tree is one app: the runner's root is the `XCUIApplication` for
/// the bundle the client named. It carries no window information because
/// there is only the one, and a failure then had no line saying whose
/// screen it was. The host knows the bundle it asked for, and says so.
#[tokio::test]
async fn an_application_root_is_marked_as_the_app_the_client_named() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(minimal_tree()))
        .mount(&server)
        .await;
    let client =
        HttpRunnerClient::with_base(server.uri()).with_target_bundle_id("jp.golia.smix.fixture");
    let tree = client.get_tree(None).await.expect("tree");
    let w = tree
        .root
        .window
        .expect("an application root says whose it is");
    assert_eq!(w.package.as_deref(), Some("jp.golia.smix.fixture"));
    assert_eq!(w.kind, smix_screen::WindowKind::Application);
    assert!(w.focused);
}

/// Named nobody: still an application window, and the package is left
/// out rather than guessed.
#[tokio::test]
async fn an_application_root_with_no_bundle_named_says_so() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(minimal_tree()))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let tree = client.get_tree(None).await.expect("tree");
    let w = tree
        .root
        .window
        .expect("an application root says whose it is");
    assert_eq!(w.package, None);
    assert_eq!(w.kind, smix_screen::WindowKind::Application);
}

#[tokio::test]
async fn get_tree_with_include_threads_query_param() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .and(query_param("include", "all-windows"))
        .respond_with(ResponseTemplate::new(200).set_body_json(minimal_tree()))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let _ = client
        .get_tree(Some(IncludeScope::AllWindows))
        .await
        .expect("tree with scope");
}

// ---- find ---------------------------------------------------------------

#[tokio::test]
async fn find_exists_true_serializes_selector_text() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/find"))
        .and(body_json(serde_json::json!({
            "selector": {"text": "Login"}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true, "found": true
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    assert!(client.find(&text_sel("Login"), None).await.unwrap());
}

// ---- tap_at_norm_coord --------------------------------------------------

#[tokio::test]
async fn tap_at_norm_coord_posts_nx_ny() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/tap-at-norm-coord"))
        .and(body_json(serde_json::json!({"nx": 0.5, "ny": 0.25})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    client.tap_at_norm_coord(0.5, 0.25).await.unwrap();
}

/// The answer of a runner that notes the field under a tap, and the one
/// request it got.
async fn noting(root: Option<[f64; 4]>, note: u64) -> (Option<u64>, serde_json::Value) {
    let answer = serde_json::json!({"ok": true, "fieldNote": note}).to_string();
    let (port, asked) = runner(
        &[("/tap-at-norm-coord", Answer::new("200 OK", answer))],
        Answer::new("404 Not Found", ""),
    );
    let landed = HttpRunnerClient::new(port)
        .tap_at_norm_coord_noting(0.5, 0.25, [0.1, 0.2, 0.8, 0.05], root)
        .await
        .unwrap();
    assert_eq!(asked.methods(), ["POST /tap-at-norm-coord"]);
    let body = asked.lock().unwrap()[0].1.clone();
    (landed.field_note, body)
}

/// A fill's tap asks for a note of the field in its box, and reads back the
/// number the runner keeps it under.
#[tokio::test]
async fn tap_at_norm_coord_noting_posts_the_box_and_reads_the_number() {
    let (number, body) = noting(None, 3).await;
    assert_eq!(
        body,
        serde_json::json!({"nx": 0.5, "ny": 0.25, "noteField": [0.1, 0.2, 0.8, 0.05]})
    );
    assert_eq!(number, Some(3));
}

/// The root the field's box was measured from goes beside it.
#[tokio::test]
async fn tap_at_norm_coord_noting_posts_the_root_of_the_box() {
    let (number, body) = noting(Some([0.0, 0.05, 1.0, 0.9]), 4).await;
    assert_eq!(
        body,
        serde_json::json!({
            "nx": 0.5, "ny": 0.25, "noteField": [0.1, 0.2, 0.8, 0.05],
            "noteRoot": [0.0, 0.05, 1.0, 0.9]
        })
    );
    assert_eq!(number, Some(4));
}

/// A burst names its count and cadence; an ordinary tap does not.
///
/// The test above passes unchanged, which is the point: adding bursts
/// left the bytes an ordinary tap puts on the wire exactly as they
/// were, so a runner that has never heard of one is unaffected.
#[tokio::test]
async fn tap_at_norm_coord_burst_posts_its_cadence() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/tap-at-norm-coord"))
        .and(body_json(serde_json::json!({
            "nx": 0.5, "ny": 0.25, "times": 10, "intervalMs": 80
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    client
        .tap_at_norm_coord_burst(0.5, 0.25, 10, Some(80), None)
        .await
        .unwrap();
}

// ---- tap (selector + mode) ---------------------------------------------

#[tokio::test]
async fn tap_posts_selector_and_mode_resolve_camel_case() {
    let server = MockServer::start().await;
    // The request body is asserted exactly (mode serializes camelCase),
    // and the response is the shape TapRoute.success emits — the
    // previous version of this test carried "camel_case" in its name
    // while asserting neither, and mocked a hand-flattened all-null
    // body no runner ever sent.
    Mock::given(method("POST"))
        .and(path("/tap"))
        .and(body_json(serde_json::json!({
            "selector": {"text": "OK"},
            "mode": "resolve",
            "lookBoundMs": 0
        })))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"ok":true,"matchedLabel":"OK","frame":{"x":20.00,"y":118.50,"w":353.00,"h":44.00},"appFrame":{"x":0.00,"y":0.00,"w":393.00,"h":852.00},"stages":{"resolveMs":12.5,"tapCallMs":0.0,"totalMs":12.5}}"#,
        ))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let result = client
        .tap_within(&text_sel("OK"), TapMode::Resolve, None, Duration::ZERO)
        .await
        .expect("tap ok");
    // The whole point of mode=resolve is the frame coming back — assert
    // it survives the parse instead of being defaulted away.
    let frame = result.frame.expect("frame populated");
    assert_eq!((frame.x, frame.y), (20.0, 118.5));
    assert!(result.app_frame.is_some(), "appFrame lost");
    let stages = result.stages.expect("stages populated");
    assert!(stages.resolve_ms > 0.0, "resolveMs defaulted to zero");
    assert_eq!(result.matched_label.as_deref(), Some("OK"));
}

// ---- find_text_by_ocr ---------------------------------------------------

/// Nowhere, one place, or every place, read top down.
#[tokio::test]
async fn where_words_were_read_keeps_every_place() {
    use smix_runner_client::{OcrFrame, OcrRead};
    let at = |ny| OcrFrame {
        nx: 0.25,
        ny,
        w: 0.5,
        h: 0.125,
    };
    let rows = [
        (r#"{"found":false,"frame":null}"#, OcrRead::Absent),
        (
            r#"{"found":true,"frame":[0.25,0.5,0.5,0.125]}"#,
            OcrRead::At(at(0.5)),
        ),
        (
            r#"{"found":true,"frame":null,"places":[[0.25,0.5,0.5,0.125],[0.25,0.0,0.5,0.125]]}"#,
            OcrRead::Several(vec![at(0.0), at(0.5)]),
        ),
    ];
    let mut read = 0;
    for (body, expected) in rows {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/find-text-by-ocr"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let client = HttpRunnerClient::with_base(server.uri());
        let said = client.find_text_by_ocr("Go", &[], "accurate").await;
        assert_eq!(said.expect("an answer"), expected, "{body}");
        read += 1;
    }
    assert_eq!(read, 3);
}

// ---- press_key ----------------------------------------------------------

#[tokio::test]
async fn press_key_serializes_camel_case_name() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/press-key"))
        .and(body_json(serde_json::json!({"key": "arrowUp"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "tree": null, "stages": null
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let _ = client.press_key(KeyName::ArrowUp).await.expect("press_key");
}

/// `back` is pressed by the route that answers whether it went back,
/// on both platforms — not injected as a keystroke no one checks.
#[tokio::test]
async fn press_key_back_goes_to_the_back_route_and_its_answer() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/back"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": false, "error": "nothing to go back from"
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/press-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "tree": null, "stages": null
        })))
        .expect(0)
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    client
        .press_key(KeyName::Back)
        .await
        .expect_err("the back route's refusal was not carried");
    server.verify().await;
}

/// A key the device has no button for is refused by name, and the
/// reason travels to the caller — an iOS simulator has no volume or
/// lock button, and "refused" alone would leave the reader guessing
/// which part of the press failed.
#[tokio::test]
async fn press_key_refusal_keeps_its_name_and_its_reason() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/press-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": false,
            "error": "no_such_button",
            "saw": "the iOS Simulator has no volumeUp button"
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let err = client
        .press_key(KeyName::VolumeUp)
        .await
        .expect_err("a refused press read as a press");
    match err {
        smix_runner_client::RunnerTransportError::RefusedNaming { kind, saw, .. } => {
            assert_eq!(kind, "no_such_button");
            assert_eq!(saw, "the iOS Simulator has no volumeUp button");
        }
        other => panic!("expected RefusedNaming, got {other:?}"),
    }
}

// ---- swipe_once ---------------------------------------------------------

#[tokio::test]
async fn swipe_once_posts_direction_camel_case() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/swipe-once"))
        .and(body_json(serde_json::json!({"direction": "down"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    client.swipe_once(SwipeDirection::Down).await.unwrap();
}

// ---- scroll ------------------------------------------------------------

// ---- system_popups envelope --------------------------------------------

#[tokio::test]
async fn system_popups_unwraps_envelope() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/system-popups"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "popups": [
                {
                    "id": "p1",
                    "type": "alert",
                    "source": "com.apple.springboard",
                    "title": "Allow notifications?",
                    "body": "",
                    "buttons": []
                }
            ]
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let popups = client.system_popups(None).await.expect("popups");
    assert_eq!(popups.len(), 1);
    assert_eq!(popups[0].id, "p1");
}

// ---- record cycle -------------------------------------------------------

#[tokio::test]
async fn record_start_stop_polls_drain_events() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/record/start"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/record/poll"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "events": []
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/record/stop"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "events": [
                {"rawCode": 1021, "timestampMs": 100.0}
            ]
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    client.start_record().await.unwrap();
    let polled = client.poll_record().await.unwrap();
    assert!(polled.is_empty());
    let final_events = client.stop_record().await.unwrap();
    assert_eq!(final_events.len(), 1);
    // The field is `raw_code` (serde camelCase → `rawCode`), matching
    // the schema the Swift `EventRecorder` actually emits.
    assert_eq!(final_events[0].raw_code, 1021);
}

// ---- error path: non-2xx ----------------------------------------------

#[tokio::test]
async fn non_2xx_returns_non_success_status_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/find"))
        .respond_with(ResponseTemplate::new(503).set_body_string("upstream down"))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let err = client.find(&text_sel("X"), None).await.unwrap_err();
    let msg = format!("{err:?}");
    assert!(msg.contains("503"), "got: {msg}");
}

// -------------------- session lifecycle --------------------------------

use smix_runner_client::{SessionCloseRequest, SessionOpenRequest, SessionRenewActivationRequest};
use smix_target::port_owner::OwnerProbe;

#[tokio::test]
async fn open_session_sends_bundle_id_and_returns_session_id() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/session/open"))
        .and(body_json(serde_json::json!({
            "bundleId": "com.example.app",
            "activate": true,
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "sessionId": "sess-abc-123",
            "activatedOnce": true,
            "serverTimeMs": 1_720_500_000_000u64,
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let req = SessionOpenRequest {
        bundle_id: "com.example.app".into(),
        activate: true,
    };
    let resp = client.open_session(&req).await.expect("session open");
    assert_eq!(resp.session_id, "sess-abc-123");
    assert!(resp.activated_once);
    assert_eq!(resp.server_time_ms, 1_720_500_000_000u64);
}

#[tokio::test]
async fn client_with_session_id_sends_session_header_on_every_request() {
    let server = MockServer::start().await;
    // Any /find request MUST carry Session-Id: sess-xyz.
    Mock::given(method("POST"))
        .and(path("/find"))
        .and(header("session-id", "sess-xyz"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true, "found": true,
        })))
        .mount(&server)
        .await;
    let mut client = HttpRunnerClient::with_base(server.uri());
    client.set_session_id("sess-xyz");
    let ok = client
        .find(&text_sel("X"), None)
        .await
        .expect("find with session header");
    assert!(ok);
}

/// Matches only requests that do NOT carry the named query parameter.
/// Sibling of [`NoHeader`], and needed for the same reason: without it
/// a probe request asking about `app=` would satisfy a test written to
/// prove the client asks about no app in particular.
struct NoQueryParam(&'static str);

impl wiremock::Match for NoQueryParam {
    fn matches(&self, request: &wiremock::Request) -> bool {
        !request.url.query_pairs().any(|(k, _)| k == self.0)
    }
}

/// Matches only requests that do NOT carry the named header. wiremock
/// has no absence matcher, and without one the clear-session test below
/// passed no matter what the client sent.
struct NoHeader(&'static str);

impl wiremock::Match for NoHeader {
    fn matches(&self, request: &wiremock::Request) -> bool {
        !request.headers.contains_key(self.0)
    }
}

#[tokio::test]
async fn client_clear_session_id_stops_sending_header() {
    let server = MockServer::start().await;
    // The mock matches ONLY a request without Session-Id, and .expect(1)
    // makes the match mandatory — a client that keeps sending the header
    // matches nothing and fails verification on drop. The old version
    // discarded the result with `let _ =`, so it passed even when
    // clear_session_id was a no-op.
    Mock::given(method("POST"))
        .and(path("/find"))
        .and(header("app-bundle-id", "com.example.app"))
        .and(NoHeader("session-id"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true, "found": false,
        })))
        .expect(1)
        .mount(&server)
        .await;
    let mut client =
        HttpRunnerClient::with_base(server.uri()).with_target_bundle_id("com.example.app");
    client.set_session_id("sess-xyz");
    client.clear_session_id();
    let found = client
        .find(&text_sel("X"), None)
        .await
        .expect("request without session-id reaches the mock");
    assert!(!found);
    server.verify().await;
}

/// `exists` is a legacy alias no current runner emits (iOS sends
/// `found`; the Android runner serves no /find at all). The client
/// still accepts it; this is the one test that says so, so the alias's
/// only coverage is labeled as what it is instead of impersonating the
/// production field in every mock.
#[tokio::test]
async fn find_accepts_legacy_exists_alias() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/find"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "exists": true
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    assert!(client.find(&text_sel("Old"), None).await.unwrap());
}

#[tokio::test]
async fn close_session_hits_close_route() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/session/close"))
        .and(body_json(serde_json::json!({ "sessionId": "sess-abc" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true,
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let resp = client
        .close_session(&SessionCloseRequest {
            session_id: "sess-abc".into(),
        })
        .await
        .expect("session close");
    assert!(resp.ok);
}

#[tokio::test]
async fn renew_session_activation_returns_activated_flag() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/session/renew-activation"))
        .and(body_json(serde_json::json!({ "sessionId": "sess-abc" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true,
            "activated": false,
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let resp = client
        .renew_session_activation(&SessionRenewActivationRequest {
            session_id: "sess-abc".into(),
        })
        .await
        .expect("renew activation");
    assert!(resp.ok);
    assert!(!resp.activated);
}

#[tokio::test]
async fn health_detail_parses_extended_body() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true,
            "runnerVersion": "1.0.3",
            "uptimeMs": 42_000u64,
            "startedAtMs": 1_765_500_000_000u64,
            "lastRequestAtMs": 1_720_500_000_000u64,
            "sessionsOpen": 2u32,
            "activationsTotal": 5u64,
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let resp = client.health_detail().await.expect("health detail");
    assert!(resp.ok);
    assert_eq!(resp.runner_version, "1.0.3");
    assert_eq!(resp.uptime_ms, 42_000);
    assert_eq!(resp.started_at_ms, Some(1_765_500_000_000));
    assert_eq!(resp.sessions_open, 2);
    assert_eq!(resp.activations_total, 5);
}

#[tokio::test]
async fn health_detail_tolerates_legacy_empty_body() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200).set_body_string(""))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let resp = client
        .health_detail()
        .await
        .expect("legacy health empty body tolerated");
    assert!(resp.ok);
    assert_eq!(resp.started_at_ms, None);
    assert_eq!(resp.runner_version, "");
}

// ---- sim-health feed --------------------------------------------------

#[tokio::test]
async fn sim_health_receives_health_ok_from_bare_probe() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let monitor =
        smix_sim_health::SimHealthMonitor::new(smix_sim_health::SimHealthConfig::default());
    let client = HttpRunnerClient::with_base(server.uri()).with_sim_health(monitor.clone());
    // Force a Degraded starting point via a failed process observation
    // so we can detect the recovery signal fed by the /health call.
    monitor.record_process("SimRenderServer", false);
    assert_eq!(monitor.state(), smix_sim_health::SimHealthState::Dead);
    monitor.record_process("SimRenderServer", true);
    // record_process alone recovers, so bare /health OK just keeps us Healthy.
    assert_eq!(monitor.state(), smix_sim_health::SimHealthState::Healthy);
    assert!(client.health().await);
    assert_eq!(monitor.state(), smix_sim_health::SimHealthState::Healthy);
}

#[tokio::test]
async fn sim_health_receives_health_fail_from_detail_5xx() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let monitor =
        smix_sim_health::SimHealthMonitor::new(smix_sim_health::SimHealthConfig::default());
    let client = HttpRunnerClient::with_base(server.uri()).with_sim_health(monitor.clone());
    let _ = client.health_detail().await;
    // A single fail with health_stale not yet reached stays classified
    // as HealthNeverSeen (Degraded) — the important thing is the feed
    // reached the monitor without panicking and the sim_health accessor works.
    let m = client.sim_health().expect("sim_health should be set");
    let evt = m.subscribe();
    // Second /health call, still 500.
    let _ = client.health_detail().await;
    drop(evt);
    // Assertion: the monitor is not Healthy anymore after two failed probes with
    // no successful history — HealthNeverSeen keeps it out of Healthy.
    assert_ne!(monitor.state(), smix_sim_health::SimHealthState::Healthy);
}

#[tokio::test]
async fn sim_health_accessor_returns_none_by_default() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    assert!(client.sim_health().is_none());
    // Without a monitor, /health still works — no feed, no crash.
    assert!(client.health().await);
}

/// A 200 body carrying `ok:false` is a refusal, not a success — eleven
/// act routes discarded the body entirely, so a tap whose terminal
/// synthesis failed (or whose handler crashed into the guarded
/// fallback) reported Ok end-to-end.
#[tokio::test]
async fn a_200_ok_false_body_is_an_error_not_a_success() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/tap-at-norm-coord"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": false
        })))
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let err = client
        .tap_at_norm_coord(0.5, 0.5)
        .await
        .expect_err("ok:false must surface");
    assert!(
        format!("{err}").contains("ok:false"),
        "refusal must say what happened: {err}"
    );
}

// The webview bridge port stopped being a literal.
//
// `webview_eval` reaches an in-app bridge on the simulator's shared
// loopback — that host is the design, recorded when the Android half
// moved to the runner's proxy. The port was not: 28080 was written into
// the URL with nothing anywhere letting a user change it, so a runner
// on any other port could not be reached at all.
//
// Parsing takes an Option<&str> rather than reading the environment, so
// these run without mutating process state. A suite that sets env vars
// to test them is a suite that fails when run in parallel with itself.

#[test]
fn webview_bridge_port_defaults_to_28080() {
    assert_eq!(
        smix_runner_client::webview_bridge_port_from(None),
        smix_runner_client::DEFAULT_WEBVIEW_BRIDGE_PORT
    );
}

#[test]
fn webview_bridge_port_reads_override() {
    assert_eq!(
        smix_runner_client::webview_bridge_port_from(Some("29999")),
        29999
    );
}

/// Unparseable falls back rather than failing the call: the same shape
/// `runner_port_from_env` already uses for SMIX_RUNNER_PORT. Pinned here
/// so it reads as the convention it is, not as an accident.
#[test]
fn webview_bridge_port_ignores_unparseable() {
    assert_eq!(
        smix_runner_client::webview_bridge_port_from(Some("nonsense")),
        smix_runner_client::DEFAULT_WEBVIEW_BRIDGE_PORT
    );
}

#[test]
fn webview_bridge_url_uses_given_port() {
    assert_eq!(
        smix_runner_client::webview_bridge_url(29999),
        "http://127.0.0.1:29999/eval"
    );
}

// ---- port ownership ----------------------------------------------------

#[tokio::test]
async fn a_port_that_reaches_nobody_is_left_to_the_connection() {
    // Port 1: adb forwards nothing to it and nothing listens on it. The
    // guard stands aside, so what the caller reads is the connection's
    // own story rather than a remark about claims — which is what an
    // iOS runner dying mid-corpus needed and did not get.
    //
    // The refusal half is judged in `port_owner`'s own tests and driven
    // end to end from the CLI, because producing "this port reaches a
    // DIFFERENT device" here would mean standing up a process whose
    // command line names a simulator.
    let client = HttpRunnerClient::with_base("http://127.0.0.1:1")
        .with_port_owner_check(Some("emulator-9999".into()), OwnerProbe::Android.checker());

    let err = client.get_tree(None).await.expect_err("nothing is there");
    let said = format!("{err}");
    assert!(
        !said.contains("refusing"),
        "a port that reaches nobody is not a misdirected port — {said}"
    );
}

#[tokio::test]
async fn a_relay_that_cannot_name_its_device_is_driven_and_said_out_loud() {
    // The Android behaviour gate reaches its runner through a
    // wire-recording proxy, which `adb forward --list` cannot see.
    // Refusing there stopped a dry run against a setup doing nothing
    // wrong, so a port served by something that cannot say which device
    // it reaches is driven — the request must arrive.
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(minimal_tree()))
        .expect(1)
        .mount(&server)
        .await;

    let client = HttpRunnerClient::with_base(server.uri())
        .with_port_owner_check(Some("emulator-6554".into()), OwnerProbe::Android.checker());

    client
        .get_tree(None)
        .await
        .expect("a relay that cannot name its device must still be driven");
    // wiremock verifies .expect(1) on drop — the request arrived.
}

/// A look does not ask whether the probe is there: the runner answers that
/// in the same `/tree` request, and once it has said present the next looks
/// read the probe's tree beside the rest of the screen. A tree that cannot
/// be had is what sends the next look back to asking.
#[tokio::test]
async fn a_probe_that_has_answered_is_not_asked_again_until_its_tree_fails() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/probe"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "present": true, "app": "dev.smix.fixture", "version": "1", "roots": 1, "quietMs": 40,
        })))
        .expect(0)
        .mount(&server)
        .await;
    let probe_tree = serde_json::json!({
        "screen": [1080, 2400],
        "roots": [{"id": 1, "testTag": "compose_submit", "text": "Submit",
                   "bounds": [0, 0, 1080, 200], "children": []}],
    });
    // Three looks read the probe's tree; the fourth finds it gone.
    Mock::given(method("GET"))
        .and(path("/probe/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(probe_tree.clone()))
        .up_to_n_times(3)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/probe/tree"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("X-Smix-Probe", "present dev.smix.fixture 1")
                .set_body_json(minimal_tree()),
        )
        .mount(&server)
        .await;
    let client =
        HttpRunnerClient::with_base(server.uri()).with_target_bundle_id("dev.smix.fixture");
    for _ in 0..3 {
        let tree = client.get_tree(None).await.expect("tree");
        assert_eq!(tree.source, smix_runner_client::TreeSource::Semantics);
    }
    // The tree is gone: this look falls back and asks again.
    let tree = client.get_tree(None).await.expect("tree");
    assert_eq!(tree.source, smix_runner_client::TreeSource::Accessibility);
    server.verify().await;
}

/// After launching the app itself, the host asks the runner to wait until
/// XCUITest sees it in front, and reads back what it saw.
#[tokio::test]
async fn a_launch_the_host_made_is_reported_to_the_runner_and_its_answer_read() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/app/launched"))
        .and(body_json(
            serde_json::json!({ "bundleId": "jp.golia.smix.fixture" }),
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "ok": true, "seen": "running-foreground" })),
        )
        .expect(1)
        .mount(&server)
        .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let seen = client
        .app_launched("jp.golia.smix.fixture", None)
        .await
        .expect("answered");
    assert_eq!(
        seen,
        smix_runner_client::AppLaunched {
            seen: "running-foreground".into(),
            of: None
        }
    );
}
