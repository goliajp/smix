//! An Apple TV has no touch screen: a flow's `swipe`, in every form, and a
//! bare `scroll` are refused by name, and the refusal names the `pressKey`
//! step to write instead.

use smix_adapter_maestro::{Adapter, RunError, parse_flow_yaml};
use smix_input::tv_swipe::UNSUPPORTED_ON_PLATFORM;
use smix_sdk::{App, HttpRunnerClient, SimctlClient, SimctlDriver};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn app_on(server: &MockServer, answer: serde_json::Value) -> App {
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer))
        .mount(server)
        .await;
    let mut client = HttpRunnerClient::with_base(server.uri());
    client.set_session_id("test-session");
    App::new(SimctlDriver::new(client), SimctlClient::new())
}

#[tokio::test]
async fn every_swipe_form_is_refused_and_told_the_press_key_step() {
    let server = MockServer::start().await;
    let television = serde_json::json!({
        "ok": false, "error": UNSUPPORTED_ON_PLATFORM, "saw": "an Apple TV has no touch screen"
    });
    let app = app_on(&server, television).await;
    let mut checked = 0;
    for (step, wanted) in [
        ("- swipe: { direction: UP }", "- pressKey: arrowDown"),
        ("- swipe: { direction: DOWN }", "- pressKey: arrowUp"),
        ("- swipe: { direction: LEFT }", "- pressKey: arrowRight"),
        ("- swipe: { direction: RIGHT }", "- pressKey: arrowLeft"),
        (
            "- swipe: { from: \"50%,80%\", to: \"50%,20%\" }",
            "- pressKey: arrowDown",
        ),
        (
            "- swipe: { start: \"10%,50%\", end: \"90%,50%\" }",
            "- pressKey: arrowLeft",
        ),
        ("- scroll", "- pressKey: arrowDown"),
    ] {
        let flow =
            parse_flow_yaml(&format!("appId: com.t\n---\n{step}\n")).expect("the step parses");
        let err = Adapter::new(&app, std::env::temp_dir())
            .run(&flow)
            .await
            .expect_err("a television takes no swipe");
        let RunError::Sdk(failure) = err else {
            panic!("an sdk failure, got {err:?}");
        };
        let said = failure.to_prompt();
        assert!(
            said.contains("Apple TV") && said.contains("tvOS"),
            "{step}: {said}"
        );
        assert!(said.contains(wanted), "{step} wants `{wanted}`: {said}");
        checked += 1;
    }
    assert_eq!(checked, 7);
}

#[tokio::test]
async fn a_device_with_a_touch_screen_swipes() {
    let server = MockServer::start().await;
    let app = app_on(&server, serde_json::json!({"ok": true})).await;
    let flow = parse_flow_yaml("appId: com.t\n---\n- swipe: { direction: UP }\n- scroll\n")
        .expect("the steps parse");
    Adapter::new(&app, std::env::temp_dir())
        .run(&flow)
        .await
        .expect("both swipes are sent");
}
