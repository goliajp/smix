//! A client asks before every request whether its device may be reached,
//! again before it sends one a second time.

use crate::plain_runner::{Answer, runner};
use smix_runner_client::{HttpRunnerClient, ReachCheck, RunnerTransportError};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Allowed `times` times and never after.
fn allowed(times: usize) -> ReachCheck {
    let asked = AtomicUsize::new(0);
    Arc::new(move || {
        if asked.fetch_add(1, Ordering::SeqCst) < times {
            return Ok(());
        }
        Err(Arc::new(std::io::Error::other("taken away")))
    })
}

fn client(port: u16, times: usize) -> HttpRunnerClient {
    HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}")).with_reach_check(allowed(times))
}

fn refused<T: std::fmt::Debug>(answer: Result<T, RunnerTransportError>) {
    let said = answer
        .expect_err("the device may not be reached")
        .to_string();
    assert!(said.contains("taken away"), "{said}");
}

#[tokio::test]
async fn nothing_is_sent_once_it_may_not_be_reached() {
    let (port, asked) = runner(&[], Answer::new("200 OK", r#"{"ok":true}"#));
    let one = client(port, 1);
    one.identity().await.expect("it may be reached once");
    assert_eq!(asked.targets().len(), 1);
    refused(one.identity().await);
    refused(one.swipe_at_norm_coord((0.5, 0.7), (0.5, 0.3)).await);
    assert_eq!(asked.targets().len(), 1, "{:?}", asked.targets());
}

/// A port nobody listens on: the first try fails to connect, and the client
/// would send again.
#[tokio::test]
async fn a_request_is_not_sent_a_second_time_once_it_may_not_be() {
    let free = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = free.local_addr().expect("its number").port();
    drop(free);
    let one = client(port, 1);
    refused(one.swipe_at_norm_coord((0.5, 0.7), (0.5, 0.3)).await);
}
