//! `GET /keyboard-state`: a runner that serves it says whether a hardware
//! keyboard is connected and what has focus; one that does not serve it is
//! its own answer, apart from both.

use smix_runner_client::{
    Focus, FocusedElement, HardwareKeyboard, HttpRunnerClient, KeyboardDevice, KeyboardState,
    RunnerTransportError,
};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const UDID: &str = "0A000000-0000-4000-8000-0000000005C1";

async fn runner(answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/keyboard-state"))
        .and(header("App-Bundle-Id", "dev.smix.fixture"))
        .respond_with(answer)
        .mount(&server)
        .await;
    server
}

async fn read_as(
    server: &MockServer,
    focus: Focus,
) -> Result<Option<KeyboardState>, RunnerTransportError> {
    HttpRunnerClient::with_base(server.uri())
        .with_target_bundle_id("dev.smix.fixture")
        .keyboard_state(focus)
        .await
}

async fn read(server: &MockServer) -> Result<Option<KeyboardState>, RunnerTransportError> {
    read_as(server, Focus::Read).await
}

#[tokio::test]
async fn a_connected_keyboard_and_the_focused_element_are_read() {
    let server = runner(ResponseTemplate::new(200).set_body_string(format!(
        r#"{{"ok":true,"hardwareKeyboard":"connected","device":"simulator","udid":"{UDID}",
            "focused":{{"identifier":"hk_two","label":"two","role":"button"}},"focusRead":true}}"#
    )))
    .await;
    assert_eq!(
        read(&server).await.expect("answered"),
        Some(KeyboardState {
            hardware_keyboard: HardwareKeyboard::Connected,
            device: KeyboardDevice::Simulator,
            udid: Some(UDID.to_string()),
            focused: Some(FocusedElement {
                identifier: "hk_two".into(),
                label: "two".into(),
                role: "button".into(),
            }),
            focus_read: true,
        })
    );
}

#[tokio::test]
async fn a_physical_device_with_nothing_focused_is_read() {
    let server = runner(ResponseTemplate::new(200).set_body_string(
        r#"{"ok":true,"hardwareKeyboard":"not-connected","device":"physical","udid":null,"focused":null,"focusRead":true}"#,
    ))
    .await;
    assert_eq!(
        read(&server).await.expect("answered"),
        Some(KeyboardState {
            hardware_keyboard: HardwareKeyboard::NotConnected,
            device: KeyboardDevice::Physical,
            udid: None,
            focused: None,
            focus_read: true,
        })
    );
}

/// The query each kind of read was sent with, as the runner received it.
async fn queries(server: &MockServer) -> Vec<Option<String>> {
    server
        .received_requests()
        .await
        .expect("requests are recorded")
        .iter()
        .map(|r| r.url.query().map(str::to_owned))
        .collect()
}

#[tokio::test]
async fn a_read_that_skips_the_focus_says_so_in_its_query_and_one_that_reads_it_has_none() {
    let server = runner(ResponseTemplate::new(200).set_body_string(
        r#"{"ok":true,"hardwareKeyboard":"connected","device":"simulator","udid":"U","focused":null,"focusRead":false}"#,
    ))
    .await;
    let skipped = read_as(&server, Focus::Skip)
        .await
        .expect("answered")
        .expect("a state");
    assert!(!skipped.focus_read);
    read_as(&server, Focus::Read).await.expect("answered");
    assert_eq!(
        queries(&server).await,
        [Some("focused=skip".to_string()), None]
    );
}

#[tokio::test]
async fn an_answer_that_does_not_say_whether_the_focus_was_read_is_malformed() {
    let server = runner(ResponseTemplate::new(200).set_body_string(
        r#"{"ok":true,"hardwareKeyboard":"connected","device":"simulator","udid":"U","focused":null}"#,
    ))
    .await;
    match read(&server).await {
        Err(RunnerTransportError::MalformedBody { detail, .. }) => {
            assert!(detail.contains("focusRead"), "{detail}");
        }
        other => panic!("nothing focused and focus unread are two answers, got {other:?}"),
    }
}

#[tokio::test]
async fn a_runner_without_the_route_is_no_keyboard_state() {
    let server = runner(ResponseTemplate::new(404)).await;
    assert_eq!(read(&server).await.expect("absent is an answer"), None);
}

#[tokio::test]
async fn the_android_runner_s_answer_for_a_route_it_lacks_is_no_keyboard_state() {
    let server = runner(ResponseTemplate::new(501).set_body_string(
        r#"{"error":"not_implemented","route":"/keyboard-state","method":"GET"}"#,
    ))
    .await;
    assert_eq!(read(&server).await.expect("absent is an answer"), None);
    let server =
        runner(ResponseTemplate::new(501).set_body_string(r#"{"error":"proxy_failed"}"#)).await;
    match read(&server).await {
        Err(RunnerTransportError::NonSuccessStatus { status: 501, .. }) => {}
        other => panic!("a 501 naming something else is an error, got {other:?}"),
    }
}

#[tokio::test]
async fn a_404_that_says_something_is_not_an_absent_route() {
    let server =
        runner(ResponseTemplate::new(404).set_body_string(r#"{"ok":false,"error":"not_found"}"#))
            .await;
    match read(&server).await {
        Err(RunnerTransportError::NonSuccessStatus { status: 404, .. }) => {}
        other => panic!("a 404 with a body is the route's own answer, got {other:?}"),
    }
}

#[tokio::test]
async fn a_state_the_host_does_not_know_is_not_read_as_either() {
    let server = runner(ResponseTemplate::new(200).set_body_string(
        r#"{"ok":true,"hardwareKeyboard":"maybe","device":"simulator","udid":null,"focused":null,"focusRead":true}"#,
    ))
    .await;
    match read(&server).await {
        Err(RunnerTransportError::MalformedBody { endpoint, detail }) => {
            assert_eq!(endpoint, "/keyboard-state");
            assert!(detail.contains("maybe"), "{detail}");
        }
        other => panic!("an unknown state is a malformed body, got {other:?}"),
    }
}

#[test]
fn a_focused_element_is_named_by_its_identifier_or_its_label() {
    let element = |identifier: &str| FocusedElement {
        identifier: identifier.into(),
        label: "two".into(),
        role: "button".into(),
    };
    assert_eq!(element("hk_two").to_string(), r#"the button "hk_two""#);
    assert_eq!(element("").to_string(), r#"the button labelled "two""#);
}
