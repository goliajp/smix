use std::io::Write;
use std::net::TcpListener;
use std::time::Duration;

use serde_json::json;
use smix_runner_client::{HttpRunnerClient, ReadBounds, RunnerTransportError};
use smix_runner_wire::typed::TypedAsk;
use smix_selector::{Selector, True};

use super::a_connection_the_runner_closes_is_not_reused::read_one_request;
use super::closed_port::keep_its_port;
use super::plain_runner::{Answer, runner};

const STATUS: &str = "500 Internal Server Error";
const RESPONSE_ONLY: &str = "CAPITALS FROM THE FIXTURE";
const ROUTES: [&str; 4] = ["/fill", "/clear", "/input-text", "/clear-text"];

fn error_body() -> String {
    json!({"error":"text_did_not_land", "message":RESPONSE_ONLY, "heldLength":25}).to_string()
}

async fn input_error(client: &HttpRunnerClient, route: &str, secret: bool) -> RunnerTransportError {
    let ask = TypedAsk {
        secret,
        ..TypedAsk::default()
    };
    let focused = Selector::Focused {
        focused: True(true),
    };
    let bounds = &ReadBounds::OF_THE_TABLE;
    let result = match route {
        "/fill" => {
            client
                .fill_paced(
                    &focused,
                    "plain input for the fixture",
                    &ask,
                    bounds,
                    None,
                    false,
                    200,
                    None,
                )
                .await
        }
        "/clear" => client.clear(&focused, &ask, bounds, None, None).await,
        "/input-text" => {
            client
                .input_text("plain input for the fixture", &ask, bounds, None)
                .await
        }
        "/clear-text" => client.clear_text(&ask, bounds, None, false).await,
        _ => unreachable!(),
    };
    result.expect_err("the fixture sends a runner error")
}

fn labelled(e: &RunnerTransportError) -> String {
    format!("{e}\n{e:?}")
}

#[tokio::test]
async fn only_secret_inputs_leave_no_runner_reply_in_the_liveness_history() {
    for route in ROUTES {
        for secret in [true, false] {
            let (port, asked) = runner(
                &[(route, Answer::new(STATUS, error_body()))],
                Answer::new("404 Not Found", ""),
            );
            let client = HttpRunnerClient::new(port).with_liveness_window(2);
            for _ in 0..2 {
                let error = input_error(&client, route, secret).await;
                assert!(matches!(
                    error,
                    RunnerTransportError::NonSuccessStatus { status: 500, .. }
                ));
                let said = labelled(&error);
                assert_eq!(said.contains(RESPONSE_ONLY), !secret, "{route}: {said}");
                assert!(said.contains("heldLength") && said.contains("25"), "{said}");
            }
            let degraded = client
                .display()
                .await
                .expect_err("the last two requests failed");
            assert!(
                matches!(&degraded, RunnerTransportError::RunnerDegraded { window: 2, non_success_recent: 2, last_endpoint, .. } if last_endpoint == route)
            );
            let said = labelled(&degraded);
            assert_eq!(said.contains(RESPONSE_ONLY), !secret, "{route}: {said}");
            assert!(said.contains("500"), "{said}");
            assert_eq!(asked.methods(), vec![format!("POST {route}"); 2]);
        }
    }
}

#[tokio::test]
async fn a_runner_that_dies_after_secret_input_keeps_its_connection_error_only() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let _held = keep_its_port(&listener);
    let port = listener.local_addr().unwrap().port();
    let stopped = std::thread::spawn(move || {
        let (mut connection, _) = listener.accept().unwrap();
        connection
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        assert!(read_one_request(&mut connection));
        drop(listener);
        let body = error_body();
        write!(connection, "HTTP/1.1 {STATUS}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    });
    let client = HttpRunnerClient::new(port).with_liveness_window(2);
    let failed = input_error(&client, "/input-text", true).await;
    assert!(matches!(
        failed,
        RunnerTransportError::NonSuccessStatus { status: 500, .. }
    ));
    assert!(!labelled(&failed).contains(RESPONSE_ONLY));
    stopped.join().unwrap();
    for _ in 0..2 {
        let failed = client
            .display()
            .await
            .expect_err("the runner has gone away");
        assert!(
            matches!(failed, RunnerTransportError::RunnerDied { .. }),
            "{failed:?}"
        );
        let said = labelled(&failed);
        assert!(said.contains("/display"), "{said}");
        assert!(!said.contains(RESPONSE_ONLY), "{said}");
    }
}

#[tokio::test]
async fn a_secret_input_app_unavailable_keeps_its_category_without_runner_text() {
    let body = json!({"ok":false,"error":"snapshot_unavailable", "reason":"not-running",
        "target":RESPONSE_ONLY,"hint":RESPONSE_ONLY})
    .to_string();
    let (port, _) = runner(
        &[("/fill", Answer::new(STATUS, body))],
        Answer::new("404 Not Found", ""),
    );
    let client = HttpRunnerClient::new(port);
    for secret in [true, false] {
        let failed = input_error(&client, "/fill", secret).await;
        assert!(
            matches!(&failed, RunnerTransportError::AppUnavailable { category: Some(category), .. }
            if category == "not-running")
        );
        let said = labelled(&failed);
        assert_eq!(said.contains(RESPONSE_ONLY), !secret, "{said}");
    }
}

#[tokio::test]
async fn input_500_still_supports_a_field_read_and_unrelated_500_errors() {
    let cases = [
        json!({"error":"no_focused_field", "message":"keyboard window above the app", "windows":[]}),
        json!({"error":"other_error", "message":"mentions no_focused_field but names another error"}),
        json!({"error":"text_did_not_land", "readOutcome":"differs", "heldLength":7,
            "heldText":"READING", "message":"the field kept other text"}),
    ];
    let answers = cases.map(|body| ("/input-text", Answer::new(STATUS, body.to_string())));
    let (port, asked) = runner(&answers, Answer::new("404 Not Found", ""));
    let client = HttpRunnerClient::new(port);
    let missing = input_error(&client, "/input-text", false).await;
    assert!(
        matches!(&missing, RunnerTransportError::RefusedNaming { kind, saw, .. }
        if kind == "no_focused_field" && saw == "keyboard window above the app")
    );
    let generic = input_error(&client, "/input-text", false).await;
    assert!(
        matches!(&generic, RunnerTransportError::NonSuccessStatus { status: 500, body, .. }
        if body.contains("other_error"))
    );
    let answer = client
        .input_text(
            "wanted",
            &TypedAsk::default(),
            &ReadBounds::OF_THE_TABLE,
            None,
        )
        .await
        .expect("a 500 with a field reading describes the field");
    assert_eq!(answer.read_outcome.as_deref(), Some("differs"));
    assert_eq!(answer.held_text.as_deref(), Some("READING"));
    assert_eq!(answer.held_length, Some(7));
    assert_eq!(asked.methods(), vec!["POST /input-text"; 3]);
}
