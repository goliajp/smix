//! A `/health` answer whose body stops before the length it declared was
//! not read: the read fails, and is not taken for a runner naming nothing.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

use smix_runner_client::{HttpRunnerClient, RunnerTransportError};

/// A runner that answers `status` declaring `declared` bytes, sends `sent`
/// and closes.
fn runner(status: &'static str, declared: usize, sent: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 && line != "\r\n" {
                line.clear();
            }
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {declared}\r\n\r\n");
            let _ = stream.write_all(format!("{head}{sent}").as_bytes());
        }
    });
    port
}

#[tokio::test]
async fn a_health_body_cut_short_fails_the_read() {
    let whole = r#"{"ok":true,"runnerVersion":"27.0.0"}"#;
    let mut checked = 0;
    for status in ["200 OK", "500 Internal Server Error"] {
        let port = runner(status, whole.len(), &whole[..12]);
        let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
        let read = client.identity().await;
        let Err(RunnerTransportError::FetchFailed { endpoint, .. }) = &read else {
            panic!("{status}: a body cut short was read as {read:?}");
        };
        assert_eq!(endpoint, "/health");
        let said = read.expect_err("failed").to_string();
        assert!(
            said.starts_with("runner /health fetch failed: "),
            "{status}: {said}"
        );
        checked += 1;
    }
    assert_eq!(checked, 2);
}

#[tokio::test]
async fn a_health_body_sent_whole_is_read() {
    let whole = r#"{"ok":true,"runnerVersion":"27.0.0"}"#;
    let port = runner("200 OK", whole.len(), whole);
    let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    let said = client.identity().await.expect("read");
    assert_eq!(said.version.as_deref(), Some("27.0.0"));
}
