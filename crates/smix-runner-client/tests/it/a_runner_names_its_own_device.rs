//! An iOS runner names the simulator it runs on, and the host takes that
//! as who the port reaches instead of listing the machine's sockets.

use smix_runner_client::{HttpRunnerClient, RunnerTransportError};
use smix_target::port_owner::OwnerProbe;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MINE: &str = "0A000000-0000-4000-8000-0000000005C1";
const OTHER: &str = "0A000000-0000-4000-8000-0000000005C2";

async fn runner_saying(device: Option<&str>) -> MockServer {
    let server = MockServer::start().await;
    let mut health = ResponseTemplate::new(200).set_body_string(r#"{"ok":true}"#);
    if let Some(d) = device {
        health = health.insert_header("X-Smix-Device", d);
    }
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(health)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/accessibility"))
        .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
        .mount(&server)
        .await;
    server
}

fn client(server: &MockServer, expected: &str) -> HttpRunnerClient {
    HttpRunnerClient::with_base(server.uri())
        .with_port_owner_check(Some(expected.to_owned()), OwnerProbe::Ios.checker())
}

#[tokio::test]
async fn a_runner_on_the_named_simulator_is_driven() {
    let server = runner_saying(Some(&MINE.to_ascii_lowercase())).await;
    client(&server, MINE)
        .accessibility()
        .await
        .expect("the port reaches the named simulator");
}

#[tokio::test]
async fn a_runner_on_another_simulator_is_refused_before_any_request() {
    let server = runner_saying(Some(OTHER)).await;
    let client = client(&server, MINE);
    for _ in 0..2 {
        let error = client
            .accessibility()
            .await
            .expect_err("wrong device was driven");
        let RunnerTransportError::Preflight { source } = error else {
            panic!("expected preflight refusal: {error}");
        };
        let Some(smix_target::TargetError::PortOwner {
            port,
            device,
            authority,
            ..
        }) = source.downcast_ref()
        else {
            panic!("missing target diagnosis: {source}");
        };
        assert_eq!(*port, server.address().port());
        assert_eq!(device.as_deref(), Some(MINE));
        assert_eq!(
            authority,
            &smix_target::port_owner::Authority::Consulted(vec![OTHER.into()])
        );
    }
    let asked: Vec<_> = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.url.path().to_owned())
        .collect();
    assert_eq!(asked, ["/health"], "something past the check was sent");
}

#[tokio::test]
async fn an_endpoint_without_a_port_preserves_the_target_error() {
    let endpoint = "http://localhost";
    let client = HttpRunnerClient::with_base(endpoint)
        .with_port_owner_check(Some(MINE.into()), OwnerProbe::Ios.checker());
    let error = client.accessibility().await.expect_err("no port to verify");
    let RunnerTransportError::Preflight { source } = error else {
        panic!("expected preflight refusal: {error}");
    };
    assert!(matches!(
        source.downcast_ref(),
        Some(smix_target::TargetError::MissingPort { endpoint: actual }) if actual == endpoint
    ));
}
