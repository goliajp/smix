//! `/windows` is read into the window list, the windows whose root the
//! runner cannot read included, and an answer that is no list is an error.

use crate::plain_runner::{Answer, Asked, runner};
use smix_runner_client::{HttpRunnerClient, RunnerTransportError};

fn runner_listing(body: &str) -> (HttpRunnerClient, Asked) {
    let (port, asked) = runner(
        &[("/windows", Answer::new("200 OK", body))],
        Answer::new("404 Not Found", ""),
    );
    (
        HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}")),
        asked,
    )
}

#[tokio::test]
async fn the_windows_are_read_as_the_runner_lists_them() {
    let (client, asked) = runner_listing(
        r#"{"status":"ok","count":2,"windows":[{"index":0,"type":3,"focused":true,"rootReadable":true,"package":"com.android.systemui"},{"index":1,"type":1,"focused":false,"rootReadable":false,"package":null}]}"#,
    );
    let listed = client.windows().await.expect("a window list").windows;
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].package, "com.android.systemui");
    assert!(listed[0].focused && listed[0].readable);
    assert!(listed[1].package.is_empty() && !listed[1].readable);
    assert_eq!(asked.methods(), ["GET /windows"]);
}

#[tokio::test]
async fn an_answer_with_no_window_list_is_not_read_as_none() {
    let (client, _) = runner_listing(r#"{"status":"ok"}"#);
    let error = client
        .windows()
        .await
        .expect_err("an answer with no list read as a list");
    assert!(
        matches!(error, RunnerTransportError::NonJsonBody { ref endpoint, .. } if endpoint == "/windows"),
        "{error}"
    );
}
