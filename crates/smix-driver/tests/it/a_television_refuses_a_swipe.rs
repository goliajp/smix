//! An Apple TV has no touch screen: its runner refuses a swipe by name, and
//! the driver says what to write instead, in the words of whoever asked.

use smix_driver::binding::BindingDriver;
use smix_driver::tv_swipe::{SwipeEntry, swipe_failure_for, swipe_refusal_for};
use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, RunnerTransportError, SimctlDriver};
use smix_input::tv_swipe::{SWIPE_ROUTE, TV_SWIPE_REFUSED, UNSUPPORTED_ON_PLATFORM, remote_key};
use smix_input::{KeyName, SwipeDirection};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A runner that answers a swipe with `answer`.
async fn runner(answer: serde_json::Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(SWIPE_ROUTE))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer))
        .mount(&server)
        .await;
    server
}

fn television() -> serde_json::Value {
    serde_json::json!({
        "ok": false, "error": UNSUPPORTED_ON_PLATFORM, "saw": "an Apple TV has no touch screen"
    })
}

fn ios(server: &MockServer) -> SimctlDriver {
    SimctlDriver::new(HttpRunnerClient::with_base(server.uri()))
}

/// The route and the name are the ones the runner's source answers with.
#[test]
fn the_runner_refuses_under_the_name_the_driver_reads() {
    let route = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../swift-bridge/Sources/SmixRunnerCore/SwipeAtCoordRoute.swift"
    ))
    .expect("the runner's swipe route");
    assert_eq!(
        route
            .matches(&format!(r#""error":"{UNSUPPORTED_ON_PLATFORM}""#))
            .count(),
        1,
        "the swipe route names one refusal `{UNSUPPORTED_ON_PLATFORM}`"
    );
    assert!(route.contains("#if os(tvOS)"), "and gives it on tvOS");
    assert!(route.contains(&format!("POST {SWIPE_ROUTE}")));
}

#[tokio::test]
async fn a_television_s_refusal_names_the_key_press_for_each_direction() {
    let mut checked = 0;
    for direction in SwipeDirection::ALL {
        let server = runner(television()).await;
        let (from, to) = direction.finger_path();
        let failure = ios(&server)
            .swipe_at_norm_coord(from, to)
            .await
            .expect_err("a television takes no swipe");
        assert_eq!(failure.message, TV_SWIPE_REFUSED);
        let said = failure.to_prompt();
        assert!(said.contains("Apple TV") && said.contains("tvOS"), "{said}");
        let key = remote_key(direction);
        assert!(
            said.contains(&SwipeEntry::Rust.press_key(key)),
            "swipe {direction}: {said}"
        );
        for entry in SwipeEntry::ALL {
            let said = swipe_failure_for(failure.clone(), entry, from, to).to_prompt();
            assert!(
                said.contains(&entry.press_key(key)),
                "{entry:?}, swipe {direction}: {said}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 28, "four directions told to seven entries");
}

// typed once: a finger going up is the remote's down arrow
#[tokio::test]
async fn a_swipe_up_is_told_the_down_arrow() {
    let server = runner(television()).await;
    let (from, to) = SwipeDirection::Up.finger_path();
    let failure = ios(&server)
        .swipe_at_norm_coord(from, to)
        .await
        .expect_err("a television takes no swipe");
    let said = failure.to_prompt();
    assert!(said.contains("app.press_key(KeyName::ArrowDown)"), "{said}");
    assert_eq!(remote_key(SwipeDirection::Up), KeyName::ArrowDown);
}

/// The entries that hold a port and no driver read the same refusal off
/// the transport error.
#[tokio::test]
async fn a_binding_reads_the_refusal_in_its_own_spelling() {
    let mut checked = 0;
    for entry in [SwipeEntry::Swift, SwipeEntry::Kotlin, SwipeEntry::Node] {
        let server = runner(television()).await;
        let (from, to) = SwipeDirection::Left.finger_path();
        let e = BindingDriver::new(server.address().port())
            .swipe_at_norm_coord(from, to)
            .await
            .expect_err("a television takes no swipe");
        let said = swipe_refusal_for(e, entry, from, to).to_string();
        assert!(said.contains("Apple TV") && said.contains("tvOS"), "{said}");
        assert!(said.contains(UNSUPPORTED_ON_PLATFORM), "{said}");
        assert!(
            said.contains(&entry.press_key(KeyName::ArrowRight)),
            "{entry:?}: {said}"
        );
        checked += 1;
    }
    assert_eq!(checked, 3);
}

/// A phone, a tablet, a watch and an Android device swipe: their runners
/// answer yes, and nothing on the host refuses for them.
#[tokio::test]
async fn a_device_with_a_touch_screen_is_not_refused() {
    let server = runner(serde_json::json!({"ok": true})).await;
    let (from, to) = SwipeDirection::Up.finger_path();
    ios(&server)
        .swipe_at_norm_coord(from, to)
        .await
        .expect("an Apple device with a touch screen swipes");
    AndroidDriver::new(HttpRunnerClient::with_base(server.uri()))
        .swipe_at_norm_coord(from, to)
        .await
        .expect("an Android device swipes");
    assert_eq!(
        server.received_requests().await.expect("recorded").len(),
        2,
        "both swipes went out"
    );
}

/// Any other failure of a swipe keeps its own words.
#[tokio::test]
async fn a_swipe_that_failed_for_another_reason_is_not_called_a_television() {
    let mut checked = 0;
    for answer in [
        serde_json::json!({"ok": false}),
        serde_json::json!({"ok": false, "error": "raised", "saw": "XCUITest raised"}),
    ] {
        let server = runner(answer).await;
        let (from, to) = SwipeDirection::Up.finger_path();
        let failure = ios(&server)
            .swipe_at_norm_coord(from, to)
            .await
            .expect_err("the swipe failed");
        let said = swipe_failure_for(failure, SwipeEntry::Flow, from, to).to_prompt();
        assert!(
            !said.contains("Apple TV") && !said.contains("pressKey"),
            "{said}"
        );
        checked += 1;
    }
    assert_eq!(checked, 2);
    let other = RunnerTransportError::RefusedNaming {
        endpoint: "/rotate-crown".to_string(),
        kind: UNSUPPORTED_ON_PLATFORM.to_string(),
        saw: "an Apple TV has no Digital Crown".to_string(),
    };
    let said = swipe_refusal_for(other, SwipeEntry::Node, (0.5, 0.7), (0.5, 0.3)).to_string();
    assert!(!said.contains("pressKey"), "{said}");
}
