//! A read whose tries did not all time out: the error is the one of the try
//! that failed another way, so whose failure it is follows that try.

use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::{HttpRunnerClient, Replay, RunnerTransportError};

/// How long each try is waited for.
const EACH: Duration = Duration::from_millis(400);

/// Read `endpoint` on `port` with every try waited for [`EACH`].
async fn read(port: u16) -> RunnerTransportError {
    let client = HttpRunnerClient::new(port);
    let url = format!("http://127.0.0.1:{port}/tap-at-norm-coord");
    client
        .send_with_retry("/tap-at-norm-coord", Replay::Safe, |c| {
            c.get(&url).timeout(EACH)
        })
        .await
        .expect_err("nothing answered")
}

/// Take the request and never answer it.
fn hold(mut s: TcpStream) {
    std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        let _ = s.read(&mut chunk);
        std::thread::sleep(Duration::from_secs(5));
    });
}

fn source(e: &RunnerTransportError) -> &reqwest::Error {
    match e {
        RunnerTransportError::FetchFailed { source, .. } => source,
        other => panic!("not FetchFailed: {other}"),
    }
}

/// Try 1 times out, try 2 goes to a port nothing listens on (port 1 of
/// loopback) and is refused, try 3 times out: the error is the refused
/// connection's.
#[tokio::test]
async fn a_read_refused_in_between_is_the_refusal() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let taken = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&taken);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(s) = stream else { continue };
            counted.fetch_add(1, Ordering::SeqCst);
            hold(s);
        }
    });
    let built = AtomicUsize::new(0);
    let client = HttpRunnerClient::new(port);
    let e = client
        .send_with_retry("/tap-at-norm-coord", Replay::Safe, |c| {
            let to = match built.fetch_add(1, Ordering::SeqCst) {
                1 => 1,
                _ => port,
            };
            c.get(format!("http://127.0.0.1:{to}/tap-at-norm-coord"))
                .timeout(EACH)
        })
        .await
        .expect_err("nothing answered");
    assert_eq!(built.load(Ordering::SeqCst), 3, "{e}");
    assert_eq!(taken.load(Ordering::SeqCst), 2, "{e}");
    assert_eq!(e.variant(), "FetchFailed", "{e}");
    assert!(source(&e).is_connect(), "{e}");
    assert_eq!(e.did_not_answer(), None, "{e}");
}

/// Try 1 times out, try 2 is read and the connection closed with no answer,
/// try 3 times out: the error is the closed connection's.
#[tokio::test]
async fn a_read_closed_in_between_is_the_close() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let taken = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&taken);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            if counted.fetch_add(1, Ordering::SeqCst) == 1 {
                let mut chunk = [0u8; 4096];
                let _ = s.read(&mut chunk);
                drop(s);
                continue;
            }
            hold(s);
        }
    });
    let e = read(port).await;
    assert_eq!(taken.load(Ordering::SeqCst), 3, "{e}");
    assert_eq!(e.variant(), "FetchFailed", "{e}");
    let closed = source(&e);
    assert!(!closed.is_timeout() && !closed.is_connect(), "{e}");
    assert!(
        crate::unanswered::why(closed).starts_with("the connection closed"),
        "{e}"
    );
    assert_eq!(e.did_not_answer(), None, "{e}");
}
