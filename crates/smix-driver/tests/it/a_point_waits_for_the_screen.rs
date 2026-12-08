//! A touch aimed at a point waits for the screen to stop moving, and says
//! what the screen was doing when it went.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use smix_driver::{AndroidDriver, ScreenAtTouch, SimctlDriver};
use smix_runner_client::HttpRunnerClient;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// A 40×80 grayscale PNG of one level.
pub fn frame(level: u8) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, 40, 80);
        e.set_color(png::ColorType::Grayscale);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().unwrap();
        w.write_image_data(&[level; 40 * 80]).unwrap();
    }
    out
}

fn app_tree(w: f64) -> serde_json::Value {
    serde_json::json!({
        "rawType": "application", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0.0, "y": 0.0, "w": w, "h": w * 2.0}, "children": []
    })
}

/// Serve a framed app and a screen that does not move, for a test about
/// something other than the wait.
pub async fn mount_a_still_screen(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(app_tree(400.0)))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/screenshot"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(frame(128)))
        .mount(server)
        .await;
}

/// Frames that change for the first `moving` shots, then hold.
struct Arriving {
    shots: Arc<AtomicUsize>,
    moving: usize,
}

impl Respond for Arriving {
    fn respond(&self, _: &Request) -> ResponseTemplate {
        let n = self.shots.fetch_add(1, Ordering::SeqCst);
        let level = if n < self.moving { (n * 40) as u8 } else { 250 };
        ResponseTemplate::new(200).set_body_bytes(frame(level))
    }
}

async fn ok_tap(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/tap-at-norm-coord"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .expect(1)
        .mount(server)
        .await;
}

fn driver(server: &MockServer) -> SimctlDriver {
    SimctlDriver::new(HttpRunnerClient::with_base(server.uri()))
}

#[tokio::test]
async fn a_point_on_a_screen_still_arriving_is_touched_once_it_stops() {
    for android in [false, true] {
        let server = MockServer::start().await;
        let tree = app_tree(400.0);
        Mock::given(method("GET"))
            .and(path("/tree"))
            .and(header("Session-Id", "active"))
            .respond_with(ResponseTemplate::new(200).set_body_json(&tree))
            .expect(1)
            .mount(&server)
            .await;
        // a look asks the probe beside the tree, whichever driver asks
        Mock::given(method("GET"))
            .and(path("/probe/tree"))
            .and(header("Session-Id", "active"))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/screenshot"))
            .and(header("Session-Id", "active"))
            .respond_with(Arriving {
                shots: Arc::new(AtomicUsize::new(0)),
                moving: 4,
            })
            .expect(6)
            .mount(&server)
            .await;
        let hit = serde_json::json!({"chain":[{"identifier":"fixture","label":"Tap","frame":tree["bounds"]}],
                                     "complete":android,"handlerWallMs":73});
        Mock::given(method("POST"))
            .and(path("/tap-at-norm-coord"))
            .and(header("Session-Id", "active"))
            .respond_with(ResponseTemplate::new(200).set_body_json(hit))
            .expect(1)
            .mount(&server)
            .await;
        let mut client = HttpRunnerClient::with_base(server.uri());
        client.set_session_id("active");
        let (at, result) = if android {
            AndroidDriver::new(client)
                .tap_at_norm_coord_with_result(0.5, 0.5)
                .await
        } else {
            SimctlDriver::new(client)
                .tap_at_norm_coord_with_result(0.5, 0.5)
                .await
        }
        .unwrap();
        assert!(matches!(at, ScreenAtTouch::Still { .. }), "{at:?}");
        assert!(at.caveat().is_none());
        assert_eq!(result.chain[0].identifier, "fixture");
        assert_eq!(result.handler_wall_ms, Some(73));
        assert_eq!(result.complete, android);
        let requests = server.received_requests().await.unwrap();
        let paths: Vec<_> = requests.iter().map(|r| r.url.path()).collect();
        let at = |wanted: &str| -> Vec<usize> {
            let found = paths.iter().enumerate().filter(|(_, p)| **p == wanted);
            found.map(|(i, _)| i).collect()
        };
        // the tree and the probe go out at once, so neither is first by rule
        let reads = [at("/tree"), at("/probe/tree"), at("/screenshot")].concat();
        assert_eq!(reads.len(), 8, "{paths:?}");
        let touch = at("/tap-at-norm-coord")[0];
        assert!(
            reads.iter().all(|read| *read < touch),
            "the touch went out before the screen was read: {paths:?}"
        );
        assert!(
            at("/tree")[0] < at("/screenshot")[0],
            "the screen was watched before the app had a frame: {paths:?}"
        );
        assert_eq!(paths.last(), Some(&"/tap-at-norm-coord"));
        server.verify().await;
    }
}

#[tokio::test]
async fn a_runner_with_no_screenshot_still_touches_and_says_it_did_not_look() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(app_tree(400.0)))
        .mount(&server)
        .await;
    ok_tap(&server).await;
    let at = driver(&server).tap_at_norm_coord(0.5, 0.5).await.unwrap();
    assert_eq!(at, ScreenAtTouch::Unseen);
    server.verify().await;
}

#[tokio::test]
async fn an_app_with_no_frame_is_not_touched() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(app_tree(0.0)))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/tap-at-norm-coord"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .expect(0)
        .mount(&server)
        .await;
    let e = driver(&server)
        .tap_at_norm_coord(0.5, 0.5)
        .await
        .unwrap_err();
    assert!(e.message.contains("no frame yet"), "{}", e.message);
    server.verify().await;
}
