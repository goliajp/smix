//! A read the runner took and never answered, at every try, is told apart
//! from a runner that could not be reached: the failure says how long it
//! was waited for, whose it is, one possible reason and what to look at.
//! A read whose tries failed another way in between takes the cause of
//! that way.

use std::io::Read;
use std::net::TcpListener;
use std::time::Duration;

use smix_driver::{RunnerTransportError, transport_cause, transport_to_failure};
use smix_error::{Cause, FailureCode};

#[test]
fn a_read_never_answered_says_how_long_whose_and_what_next() {
    let failure = transport_to_failure(RunnerTransportError::NoAnswerWithin {
        endpoint: "/tree".into(),
        tries: 3,
        each: Duration::from_millis(20_500),
    });
    assert_eq!(failure.code, FailureCode::DriverError);
    assert_eq!(failure.cause, Cause::Host);
    assert_eq!(
        failure.message,
        "the runner took the /tree request and did not answer within 61.5 s (3 tries of 20.5 s)"
    );
    assert_eq!(
        failure.hint.as_deref(),
        Some(
            "the runner may be waiting on the app under test, for example on a main thread \
             kept busy; look at the screen (`smix sim screenshot --device <device> <out.png>`) and at the \
             app's own log before reading again"
        )
    );
    assert!(!failure.message.contains("could not be reached"));
}

/// A read whose try was refused: nothing listens on port 1 of loopback.
#[tokio::test]
async fn a_read_refused_in_between_is_the_host_s() {
    let refused = reqwest::Client::new()
        .get("http://127.0.0.1:1/tree")
        .send()
        .await
        .expect_err("nothing listens on port 1");
    assert!(refused.is_connect());
    let e = RunnerTransportError::FetchFailed {
        endpoint: "/tree".into(),
        source: refused,
    };
    assert_eq!(transport_cause(&e), Cause::Host);
}

/// A read whose try was taken and the connection closed with no answer:
/// whose that is the error does not say beyond smix's runner not answering.
#[tokio::test]
async fn a_read_closed_in_between_is_smix_s() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().expect("the read");
        let mut chunk = [0u8; 4096];
        let _ = s.read(&mut chunk);
    });
    let closed = reqwest::Client::new()
        .get(format!("http://127.0.0.1:{port}/tree"))
        .send()
        .await
        .expect_err("closed with no answer");
    assert!(!closed.is_connect() && !closed.is_timeout(), "{closed}");
    let e = RunnerTransportError::FetchFailed {
        endpoint: "/tree".into(),
        source: closed,
    };
    assert!(!e.the_runner_reset_the_connection(), "{e}");
    assert_eq!(transport_cause(&e), Cause::Smix);
}
