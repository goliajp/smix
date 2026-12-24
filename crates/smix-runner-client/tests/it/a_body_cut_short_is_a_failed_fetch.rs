//! An answer whose body stops before the length it declared was not read:
//! every read that needs a body to say what a status means fails as a
//! fetch, and none reports the status with an empty body.

use std::io::{BufRead, BufReader, Read, Write};
use std::time::Duration;

use crate::plain_runner::stand_in::serving;
use smix_runner_client::{HttpRunnerClient, RunnerTransportError, TapMode};
use smix_selector::{Modifiers, Pattern, Selector};

const NOT_FOUND: &str = r#"{"ok":false,"error":"not_found"}"#;

/// A runner that reads each request whole, answers `status` declaring all
/// of `body`, sends half of it and closes.
fn cutting(status: &'static str, body: &'static str) -> HttpRunnerClient {
    let port = serving(move |incoming| {
        for mut stream in incoming {
            let mut reader = BufReader::new(&*stream);
            let mut length = 0usize;
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 && line != "\r\n" {
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().expect("length");
                }
                line.clear();
            }
            let mut sent = vec![0; length];
            reader.read_exact(&mut sent).expect("the request's body");
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(format!("{head}{}", &body[..body.len() / 2]).as_bytes());
        }
    });
    HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"))
}

fn email() -> Selector {
    Selector::Text {
        text: Pattern::text("Email"),
        modifiers: Modifiers::default(),
    }
}

/// `read` is a failed fetch of `route`.
fn failed_fetch<T: std::fmt::Debug>(read: Result<T, RunnerTransportError>, route: &str) -> usize {
    assert!(
        matches!(&read, Err(RunnerTransportError::FetchFailed { endpoint, .. }) if endpoint == route),
        "{route}: a body cut short was read as {read:?}"
    );
    1
}

#[tokio::test]
async fn a_status_whose_body_was_cut_short_is_a_failed_fetch() {
    let mut checked = 0;
    let not_found = || cutting("404 Not Found", NOT_FOUND);
    let failed = || cutting("500 Internal Server Error", NOT_FOUND);
    checked += failed_fetch(not_found().display().await, "/display");
    checked += failed_fetch(
        failed().coordinate_space(0.5, 0.5).await,
        "/coordinate-space",
    );
    checked += failed_fetch(failed().screenshot().await, "/screenshot");
    checked += failed_fetch(
        failed().system_popup_action("popup", "button").await,
        "/system-popup-action",
    );
    checked += failed_fetch(failed().health_detail().await, "/health");
    checked += failed_fetch(
        cutting("200 OK", r#"{"ok":true,"runnerVersion":"27.0.0"}"#)
            .health_detail()
            .await,
        "/health",
    );
    assert_eq!(checked, 6);
}

/// An act refused is refused whatever became of the words after the status:
/// the caller may send it again. The body is not empty, which would be read
/// as a runner without the route.
#[tokio::test]
async fn an_act_whose_refusal_was_cut_short_keeps_its_status() {
    let read = cutting("404 Not Found", NOT_FOUND)
        .tap_within(
            &email(),
            TapMode::DaemonProxySynthesize,
            None,
            Duration::ZERO,
        )
        .await;
    assert!(
        matches!(&read, Err(RunnerTransportError::NonSuccessStatus { status: 404, body, .. })
            if body.contains("cut short")),
        "{read:?}"
    );
}
