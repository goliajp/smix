//! A swipe direction is the way the finger travels; a scroll direction is
//! which way to look for content. Both are read off what reaches the runner.

use smix_sdk::{App, HttpRunnerClient, SimctlClient, SimctlDriver, SwipeDirection};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn runner() -> (MockServer, App) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .mount(&server)
        .await;
    let mut client = HttpRunnerClient::with_base(server.uri());
    client.set_session_id("test-session");
    let app = App::new(SimctlDriver::new(client), SimctlClient::new());
    (server, app)
}

/// Every request the runner got, as (route, body).
async fn asked(server: &MockServer) -> Vec<(String, serde_json::Value)> {
    server
        .received_requests()
        .await
        .expect("request recording is on")
        .iter()
        .map(|r| {
            (
                r.url.path().to_string(),
                serde_json::from_slice(&r.body).expect("a json body"),
            )
        })
        .collect()
}

fn a_coordinate_swipe(path: ((f64, f64), (f64, f64))) -> (String, serde_json::Value) {
    let (from, to) = path;
    (
        "/swipe-at-norm-coord".to_string(),
        serde_json::json!({"fromNx": from.0, "fromNy": from.1, "toNx": to.0, "toNy": to.1}),
    )
}

#[tokio::test]
async fn swipe_once_moves_the_finger_the_way_the_word_says() {
    for direction in SwipeDirection::ALL {
        let (server, app) = runner().await;
        app.swipe_once(direction).await.expect("the swipe is sent");
        assert_eq!(
            asked(&server).await,
            vec![a_coordinate_swipe(direction.finger_path())],
            "swipe_once({direction}) must be one coordinate swipe along the finger's path"
        );
    }
}

#[tokio::test]
async fn scroll_screen_still_moves_the_finger_away_from_what_it_looks_for() {
    for direction in SwipeDirection::ALL {
        let (server, app) = runner().await;
        app.scroll_screen(direction)
            .await
            .expect("the scroll is sent");
        assert_eq!(
            asked(&server).await,
            vec![a_coordinate_swipe(direction.opposite().finger_path())],
            "scroll_screen({direction}) looks {direction}, so the finger goes the other way"
        );
    }
    // the meaning itself, typed once: looking down drags the finger up
    let (server, app) = runner().await;
    app.scroll_screen(SwipeDirection::Down).await.expect("sent");
    assert_eq!(
        asked(&server).await,
        vec![a_coordinate_swipe(((0.5, 0.7), (0.5, 0.3)))]
    );
}
