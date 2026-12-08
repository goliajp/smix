//! One step of a bare scroll goes out on `/scroll-screen` from both
//! drivers, and a runner built before that route is called what it is.

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, SimctlDriver};
use smix_input::SwipeDirection;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ROUTE: &str = "/scroll-screen";

async fn runner(answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(ROUTE))
        .respond_with(answer)
        .mount(&server)
        .await;
    server
}

fn drivers(server: &MockServer) -> [(&'static str, Box<dyn Driver>); 2] {
    let client = || HttpRunnerClient::with_base(server.uri());
    [
        ("ios", Box::new(SimctlDriver::new(client()))),
        ("android", Box::new(AndroidDriver::new(client()))),
    ]
}

#[tokio::test]
async fn both_drivers_send_where_the_scroll_looks_and_the_finger_s_path() {
    let server =
        runner(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true}))).await;
    for (platform, driver) in drivers(&server) {
        let sent = driver
            .scroll_screen(&SwipeDirection::Down.screen_scroll())
            .await;
        assert!(sent.is_ok(), "{platform}: {sent:?}");
    }
    let asked: Vec<(String, serde_json::Value)> = server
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
        .collect();
    let one = (
        ROUTE.to_string(),
        serde_json::json!({
            "direction": "down", "fromNx": 0.5, "fromNy": 0.7, "toNx": 0.5, "toNy": 0.3
        }),
    );
    assert_eq!(asked, vec![one.clone(), one]);
}

/// The Android runner's own answer to a path it does not serve, read from
/// its source: a 501 whose body names the error `not_implemented`.
#[test]
fn the_android_runner_answers_an_unknown_path_with_a_named_501() {
    let read = |rel: &str| {
        std::fs::read_to_string(format!(
            "{}/../../android-runner/app/src/{rel}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .expect("the Android runner's source")
    };
    let server = read("androidTest/kotlin/dev/smix/runner/SmixHttpServer.kt");
    assert_eq!(
        server
            .matches("else -> serveNotImplemented(uri, session.method.name)")
            .count(),
        1
    );
    assert_eq!(server.matches("Response.Status.NOT_IMPLEMENTED").count(), 1);
    let wire = read("main/kotlin/dev/smix/runner/SessionWire.kt");
    assert_eq!(
        wire.matches(r#".put("error", "not_implemented")"#).count(),
        1
    );
}

/// The Apple runner's HTTP server answers a path with no handler with a
/// bare 404; the Android runner's with the 501 the test above reads.
#[tokio::test]
async fn a_runner_built_before_the_route_is_called_older_than_this_smix() {
    let not_implemented =
        serde_json::json!({"error": "not_implemented", "route": ROUTE, "method": "POST"});
    let mut checked = 0;
    for (platform, answer) in [
        ("ios", ResponseTemplate::new(404)),
        (
            "android",
            ResponseTemplate::new(501).set_body_json(not_implemented),
        ),
    ] {
        let server = runner(answer).await;
        let [ios, android] = drivers(&server);
        let (_, driver) = if platform == "ios" { ios } else { android };
        let said = driver
            .scroll_screen(&SwipeDirection::Down.screen_scroll())
            .await
            .expect_err("the runner has no such route")
            .to_prompt();
        for part in [
            "`/scroll-screen`",
            "older than this smix",
            "`smix runner down --device <device>`",
            "`smix runner up --device <device>`",
        ] {
            assert!(said.contains(part), "{platform} wants {part:?}: {said}");
        }
        checked += 1;
    }
    assert_eq!(checked, 2);
}
