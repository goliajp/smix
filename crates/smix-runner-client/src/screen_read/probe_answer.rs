//! What a host says when the probe's tree could not be had.

use crate::RunnerTransportError;

/// Said when there is no probe to ask, or it answered without a tree.
pub(super) const NO_SEMANTICS: &str = "no semantics tree here: the app in front carries no \
    smix probe, or no application window holds the focus. `smix tree` without --reader takes \
    the accessibility tree in that case.";

/// A runner's answer, or its own reason for refusing: the `why` of the
/// refusal's body when it gave one.
pub(super) fn said<T>(answer: Result<T, RunnerTransportError>) -> Result<T, String> {
    answer.map_err(|e| match e {
        RunnerTransportError::NonSuccessStatus {
            endpoint,
            status,
            body,
        } => {
            let why = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("why")?.as_str().map(str::to_owned));
            format!("{endpoint} answered {status}: {}", why.unwrap_or(body))
        }
        other => other.to_string(),
    })
}

/// Why `/probe` says there is no probe, or `None` when it says there is.
pub(super) fn absent(probe: &serde_json::Value) -> Option<String> {
    if probe.get("present").and_then(serde_json::Value::as_bool) == Some(true) {
        return None;
    }
    let why = probe.get("why").and_then(|w| w.as_str());
    Some(why.unwrap_or(NO_SEMANTICS).to_string())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::NO_SEMANTICS;
    use crate::{HttpRunnerClient, RunnerTransportError};

    const PRESENT: &str = r#"{"present":true,"app":"dev.smix.fixture"}"#;

    /// A loopback runner whose `/probe` answers `probe` and whose
    /// `/probe/tree` answers `status` with `body`.
    fn runner(probe: &'static str, status: &'static str, body: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut s = stream.expect("accept");
                let mut chunk = [0u8; 4096];
                let n = s.read(&mut chunk).expect("read the request");
                let line = String::from_utf8_lossy(&chunk[..n]);
                let (status, body) = if line.starts_with("GET /probe/tree") {
                    (status, body)
                } else {
                    ("200 OK", probe)
                };
                let reply = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\n\
                     content-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                s.write_all(reply.as_bytes()).expect("answer");
            }
        });
        port
    }

    async fn semantics_only(port: u16) -> String {
        let client = HttpRunnerClient::new(port).with_target_bundle_id("dev.smix.fixture");
        match client.semantics_tree_only().await {
            Err(RunnerTransportError::NonSuccessStatus { body, .. }) => body,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_tree_the_runner_could_not_read_says_why() {
        let why = "dev.smix.fixture did not answer within 5 s";
        let port = runner(
            PRESENT,
            "503 Service Unavailable",
            r#"{"error":"no tree","why":"dev.smix.fixture did not answer within 5 s"}"#,
        );
        let body = semantics_only(port).await;
        assert!(body.contains(why), "expected the runner's why in {body:?}");
    }

    #[tokio::test]
    async fn a_probe_with_an_empty_screen_is_still_no_tree() {
        let port = runner(PRESENT, "200 OK", r#"{"screen":[1080,2400],"roots":[]}"#);
        assert_eq!(semantics_only(port).await, NO_SEMANTICS);
    }

    #[tokio::test]
    async fn an_app_without_a_probe_is_refused_with_the_runners_reason() {
        let why = "com.android.settings declares no smix probe";
        let port = runner(
            r#"{"present":false,"why":"com.android.settings declares no smix probe"}"#,
            "200 OK",
            "[]",
        );
        let body = semantics_only(port).await;
        assert!(body.contains(why), "expected /probe's why in {body:?}");
    }
}
