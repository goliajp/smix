//! A runner that took the connection and reset it is the host's failure,
//! as a refused connection is: either way the runner that was there is
//! gone. It is judged from the error's kind under reqwest's, never from
//! the words, and the sentence never says that nothing reached the device.

use smix_driver::{RunnerTransportError, transport_cause, transport_to_failure};
use smix_error::Cause;
use std::io::Read;

/// The error of a request to a server that does `then` once the request
/// has arrived.
async fn asked(then: fn(std::net::TcpStream)) -> reqwest::Error {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        if let Ok((s, _)) = listener.accept() {
            // the request is in the socket's buffer before anything closes
            let _ = s.peek(&mut [0u8; 1]);
            then(s);
        }
    });
    reqwest::Client::builder()
        .pool_max_idle_per_host(0)
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("client")
        .post(format!("http://127.0.0.1:{port}/tap"))
        .body("{}")
        .send()
        .await
        .expect_err("nothing answered")
}

/// Closed with the request unread: the system resets the connection.
fn reset(s: std::net::TcpStream) {
    drop(s);
}

/// The request read to its end, then closed: an ordinary close. The head
/// and the body may come in separate reads, and a close with any of them
/// unread would be a reset.
fn read_and_closed(mut s: std::net::TcpStream) {
    let mut got = Vec::new();
    let mut chunk = [0u8; 4096];
    while !whole_request(&got) {
        let n = s.read(&mut chunk).expect("the request");
        assert_ne!(n, 0, "the client closed before its request was whole");
        got.extend_from_slice(&chunk[..n]);
    }
    drop(s);
}

/// Whether `got` holds a request's head and all of the body its
/// `content-length` names.
fn whole_request(got: &[u8]) -> bool {
    let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let head = String::from_utf8_lossy(&got[..end]).to_ascii_lowercase();
    let length: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .map_or(0, |v| v.trim().parse().expect("a length"));
    got.len() >= end + 4 + length
}

#[tokio::test]
async fn a_reset_is_read_from_the_error_s_kind() {
    let was_reset = RunnerTransportError::SentWithoutAnswer {
        endpoint: "/tap".into(),
        source: asked(reset).await,
    };
    assert!(was_reset.the_runner_reset_the_connection(), "{was_reset}");
    let closed = RunnerTransportError::SentWithoutAnswer {
        endpoint: "/tap".into(),
        source: asked(read_and_closed).await,
    };
    assert!(!closed.the_runner_reset_the_connection(), "{closed}");
}

#[tokio::test]
async fn an_action_whose_connection_was_reset_is_the_host_s_and_may_have_happened() {
    let failure = transport_to_failure(RunnerTransportError::SentWithoutAnswer {
        endpoint: "/tap".into(),
        source: asked(reset).await,
    });
    assert_eq!(failure.cause, Cause::Host, "{}", failure.to_prompt());
    assert!(!failure.no_runner_answered);
    let said = failure.to_prompt();
    assert!(said.contains("may already have happened"), "{said}");
    assert!(!said.contains("nothing was sent"), "{said}");
}

#[tokio::test]
async fn a_read_whose_connection_was_reset_is_the_host_s() {
    let failure = transport_to_failure(RunnerTransportError::FetchFailed {
        endpoint: "/tree".into(),
        source: asked(reset).await,
    });
    assert_eq!(failure.cause, Cause::Host, "{}", failure.to_prompt());
    assert!(!failure.no_runner_answered);
    let said = failure.to_prompt();
    assert!(!said.contains("nothing was sent"), "{said}");
}

#[tokio::test]
async fn a_close_with_no_answer_still_does_not_say_whose_it_is() {
    let closed = RunnerTransportError::SentWithoutAnswer {
        endpoint: "/tap".into(),
        source: asked(read_and_closed).await,
    };
    assert_eq!(transport_cause(&closed), Cause::Unknown, "{closed}");
}

#[test]
fn a_runner_that_died_after_answering_is_the_host_s_and_exit_6() {
    let died = RunnerTransportError::RunnerDied {
        last_seen_ms: 12,
        last_error: "connection refused".to_string(),
    };
    assert_eq!(transport_cause(&died), Cause::Host);
    let failure = transport_to_failure(died);
    // it answered once: not a port nothing answered on, but gone all the same
    assert!(!failure.no_runner_answered);
    assert!(failure.runner_hung_up, "{}", failure.to_prompt());
}
