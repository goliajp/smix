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

/// The gesture a bare scroll made for each direction, read off the runner
/// before the scroll had a route of its own: where it looks, then
/// fromNx, fromNy, toNx, toNy.
const SCROLL_GESTURES: [(SwipeDirection, [f64; 4]); 4] = [
    (SwipeDirection::Up, [0.5, 0.3, 0.5, 0.7]),
    (SwipeDirection::Down, [0.5, 0.7, 0.5, 0.3]),
    (SwipeDirection::Left, [0.3, 0.5, 0.7, 0.5]),
    (SwipeDirection::Right, [0.7, 0.5, 0.3, 0.5]),
];

#[tokio::test]
async fn a_scroll_makes_the_gesture_it_always_made() {
    let mut checked = 0;
    for (looking, [from_nx, from_ny, to_nx, to_ny]) in SCROLL_GESTURES {
        let (server, app) = runner().await;
        app.scroll_screen(looking)
            .await
            .expect("the scroll is sent");
        assert_eq!(
            asked(&server).await,
            vec![(
                "/swipe-at-norm-coord".to_string(),
                serde_json::json!({
                    "fromNx": from_nx, "fromNy": from_ny, "toNx": to_nx, "toNy": to_ny
                }),
            )],
            "scroll_screen({looking})"
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
    let mut looked: Vec<_> = SCROLL_GESTURES.iter().map(|(d, _)| *d).collect();
    looked.dedup();
    assert_eq!(looked, SwipeDirection::ALL, "one row for each direction");
}

/// A runner on an Apple TV: it refuses a swipe by name.
async fn television() -> (MockServer, App) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": false,
            "error": smix_input::tv_swipe::UNSUPPORTED_ON_PLATFORM,
            "saw": "an Apple TV has no touch screen"
        })))
        .mount(&server)
        .await;
    let mut client = HttpRunnerClient::with_base(server.uri());
    client.set_session_id("test-session");
    let app = App::new(SimctlDriver::new(client), SimctlClient::new());
    (server, app)
}

/// An Apple TV has no touch screen: every swipe the SDK can send is
/// refused by name, and the refusal names the key press to write.
#[tokio::test]
async fn an_apple_tv_refuses_every_swipe_and_names_the_key_press() {
    use smix_input::tv_swipe::{SwipeEntry, remote_key};
    let (_server, app) = television().await;
    let mut checked = 0;
    for direction in SwipeDirection::ALL {
        let (from, to) = direction.finger_path();
        let wanted = SwipeEntry::Rust.press_key(remote_key(direction));
        for (form, refused) in [
            ("swipe_once", app.swipe_once(direction).await),
            ("swipe_at_coord", app.swipe_at_coord(from, to).await),
            (
                "scroll_screen",
                app.scroll_screen(direction.opposite()).await,
            ),
        ] {
            let said = refused
                .expect_err("a television takes no swipe")
                .to_prompt();
            assert!(
                said.contains("Apple TV") && said.contains("tvOS"),
                "{form}: {said}"
            );
            assert!(said.contains(&wanted), "{form} {direction}: {said}");
            checked += 1;
        }
    }
    assert_eq!(checked, 12, "three forms, four directions");
    // typed once
    let said = app.swipe_once(SwipeDirection::Up).await.unwrap_err();
    assert!(
        said.to_prompt()
            .contains("app.press_key(KeyName::ArrowDown)"),
        "{said}"
    );
}
