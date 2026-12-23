//! A runner that answers `/health` with another status answered.
//!
//! The probe said "never answered" for any `/health` that was not 2xx, so
//! a runner that answered 500 was reported as no runner on the port, with
//! the advice to start one beside it.

use smix_runner_client::{HttpRunnerClient, NEVER_ANSWERED, RunnerTransportError};

use super::plain_runner::{Answer, runner};

#[tokio::test]
async fn a_health_that_answers_500_is_a_status_and_a_body() {
    let (port, _asked) = runner(
        &[(
            "/health",
            Answer::new("500 Internal Server Error", "the session store is closed"),
        )],
        Answer::new("200 OK", "{}"),
    );
    let failed = HttpRunnerClient::new(port)
        .ensure_reachable()
        .await
        .expect_err("a 500 is not reachable");
    let said = failed.to_string();
    assert!(!said.contains(NEVER_ANSWERED), "{said}");
    assert_eq!(
        said,
        "runner /health returned status 500: the session store is closed"
    );
    assert!(
        matches!(
            failed,
            RunnerTransportError::NonSuccessStatus { status: 500, .. }
        ),
        "{failed:?}"
    );
}

#[tokio::test]
async fn the_body_it_answered_is_kept_to_its_start() {
    let long = "x".repeat(900);
    let (port, _asked) = runner(
        &[("/health", Answer::new("503 Service Unavailable", long))],
        Answer::new("200 OK", "{}"),
    );
    let said = HttpRunnerClient::new(port)
        .ensure_reachable()
        .await
        .expect_err("a 503 is not reachable")
        .to_string();
    let body = said
        .strip_prefix("runner /health returned status 503: ")
        .unwrap_or_else(|| panic!("{said}"));
    assert_eq!(body, format!("{}…", "x".repeat(200)), "{said}");
}

#[tokio::test]
async fn a_port_nothing_listens_on_never_answered() {
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.local_addr().expect("addr").port()
    };
    let said = HttpRunnerClient::new(port)
        .ensure_reachable()
        .await
        .expect_err("nothing listens there")
        .to_string();
    assert!(said.contains(NEVER_ANSWERED), "{said}");
}
