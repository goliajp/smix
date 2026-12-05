//! A binding can read both observations from a single settled touch.
use serde_json::json;
use smix_driver::{AndroidDriver, IosDriver, ScreenAtTouch};
use smix_runner_client::HttpRunnerClient;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn both_platforms_return_the_original_hit_after_settling_in_the_same_session() {
    for android in [false, true] {
        let server = MockServer::start().await;
        let bounds = json!({"x":0,"y":0,"w":100,"h":200});
        let tree = json!({"rawType":"application","enabled":true,"selected":false,
            "hasFocus":false,"visible":true,"bounds":bounds,"children":[]});
        Mock::given(method("GET"))
            .and(path("/tree"))
            .and(header("Session-Id", "active"))
            .respond_with(ResponseTemplate::new(200).set_body_json(tree))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/screenshot"))
            .and(header("Session-Id", "active"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(still_frame()))
            .mount(&server)
            .await;
        let hit = json!({"chain":[{"identifier":"fixture","label":"Tap","frame":bounds}],
            "complete":android,"handlerWallMs":73});
        Mock::given(method("POST"))
            .and(path("/tap-at-norm-coord"))
            .and(header("Session-Id", "active"))
            .respond_with(ResponseTemplate::new(200).set_body_json(&hit))
            .expect(1)
            .mount(&server)
            .await;
        let mut client = HttpRunnerClient::with_base(server.uri());
        client.set_session_id("active");
        let (screen, result) = if android {
            AndroidDriver::new(client)
                .tap_at_norm_coord_with_result(0.5, 0.5)
                .await
        } else {
            IosDriver::new(client)
                .tap_at_norm_coord_with_result(0.5, 0.5)
                .await
        }
        .unwrap();
        assert!(matches!(screen, ScreenAtTouch::Still { .. }), "{screen:?}");
        assert_eq!(result.complete, android);
        assert_eq!(result.handler_wall_ms, Some(73));
        assert_eq!(result.chain[0].identifier, "fixture");
        let requests = server.received_requests().await.unwrap();
        let paths: Vec<_> = requests.iter().map(|req| req.url.path()).collect();
        assert_eq!(paths.first(), Some(&"/tree"));
        assert_eq!(paths.last(), Some(&"/tap-at-norm-coord"));
        assert!(paths.iter().filter(|p| **p == "/screenshot").count() >= 2);
    }
}

fn still_frame() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 40, 80);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[80; 3200])
        .unwrap();
    bytes
}
