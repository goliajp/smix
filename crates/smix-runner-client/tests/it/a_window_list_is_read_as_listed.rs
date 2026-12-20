//! `/windows` is read into the window list, the windows whose root the
//! runner cannot read included, and an answer that is no list is an error.

use smix_runner_client::{HttpRunnerClient, RunnerTransportError};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn runner_listing(body: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/windows"))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn the_windows_are_read_as_the_runner_lists_them() {
    let server = runner_listing(
        r#"{"status":"ok","count":2,"windows":[{"index":0,"type":3,"focused":true,"rootReadable":true,"package":"com.android.systemui"},{"index":1,"type":1,"focused":false,"rootReadable":false,"package":null}]}"#,
    )
    .await;
    let listed = HttpRunnerClient::with_base(server.uri())
        .windows()
        .await
        .expect("a window list")
        .windows;
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].package, "com.android.systemui");
    assert!(listed[0].focused && listed[0].readable);
    assert!(listed[1].package.is_empty() && !listed[1].readable);
}

#[tokio::test]
async fn an_answer_with_no_window_list_is_not_read_as_none() {
    let server = runner_listing(r#"{"status":"ok"}"#).await;
    let error = HttpRunnerClient::with_base(server.uri())
        .windows()
        .await
        .expect_err("an answer with no list read as a list");
    assert!(
        matches!(error, RunnerTransportError::NonJsonBody { ref endpoint, .. } if endpoint == "/windows"),
        "{error}"
    );
}
