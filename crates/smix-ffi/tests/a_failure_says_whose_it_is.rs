//! A failed call reaches the Swift and Kotlin SDKs with the code the CLI
//! gives the same error and whose failure it is, beside its own words.

use std::sync::Arc;

use smix_ffi::driving::{DriveError, SmixDriver, SmixSession};

#[path = "../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;
use plain_runner::{Answer, Asked};

const OURS: &str = env!("CARGO_PKG_VERSION");

fn apple_health(version: &str) -> Answer {
    Answer::new(
        "200 OK",
        format!(r#"{{"ok":true,"runnerVersion":"{version}","uptimeMs":12}}"#),
    )
}

/// A session on a runner that serves `/health` as runner `version` and has
/// no other route but opening a session.
async fn session_without_routes(version: &str) -> (Arc<SmixSession>, Asked) {
    let (port, asked) = plain_runner::runner(
        &[
            (
                "/session/open",
                Answer::new("200 OK", r#"{"sessionId":"s-1","ok":true}"#),
            ),
            ("/health", apple_health(version)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let session = SmixDriver::new(port)
        .open_session("com.example.app".to_string(), None)
        .await
        .expect("session opens");
    (session, asked)
}

/// The fields of a failed call: code, whose failure it is, the hint and the words.
fn read(err: DriveError) -> (Option<String>, String, Option<String>, String) {
    match err {
        DriveError::Transport {
            detail,
            code,
            whose,
            hint,
        } => (code, whose, hint, detail),
        DriveError::Cancelled => panic!("cancelled"),
    }
}

#[tokio::test]
async fn nothing_on_the_port_is_the_machine_s() {
    // port 1 of loopback: nothing listens there
    let err = SmixDriver::new(1)
        .tree(None)
        .await
        .expect_err("nothing listens");
    let (code, cause, _, detail) = read(err);
    assert_eq!(
        (code.as_deref(), cause.as_str()),
        (Some("DRIVER_ERROR"), "host"),
        "{detail}"
    );
}

#[tokio::test]
async fn a_route_the_runner_lacks_names_the_runner() {
    let (session, asked) = session_without_routes("26.16.0").await;
    let err = session
        .tap_by_id("save".to_string(), 0, None)
        .await
        .expect_err("no /tap-by-id route");
    let (code, cause, hint, detail) = read(err);
    assert_eq!(detail, "runner /tap-by-id returned status 404: ");
    assert_eq!(
        (code.as_deref(), cause.as_str()),
        (Some("DRIVER_ERROR"), "smix")
    );
    let hint = hint.expect("a hint");
    assert!(
        hint.contains(&format!(
            "Its `/health` says it is runner 26.16.0; this smix is {OURS}."
        )),
        "{hint}"
    );
    assert_eq!(
        asked.methods(),
        ["POST /session/open", "POST /tap-by-id", "GET /health"]
    );
}

#[tokio::test]
async fn a_key_the_runner_has_no_route_for_names_the_runner() {
    let (session, asked) = session_without_routes(OURS).await;
    let err = session
        .press_key("return".to_string(), None)
        .await
        .expect_err("no /press-key route");
    let (code, cause, hint, _) = read(err);
    assert_eq!(
        (code.as_deref(), cause.as_str()),
        (Some("DRIVER_ERROR"), "smix")
    );
    assert!(
        hint.as_deref()
            .is_some_and(|h| h.ends_with("this runner build does not serve `/press-key`.")),
        "{hint:?}"
    );
    let health = asked
        .methods()
        .iter()
        .filter(|m| *m == "GET /health")
        .count();
    assert_eq!(health, 1, "{:?}", asked.methods());
}

#[tokio::test]
async fn a_value_refused_before_any_request_is_the_caller_s() {
    let (session, asked) = session_without_routes(OURS).await;
    let mut checked = 0;
    for err in [
        session
            .press_key("banana".to_string(), None)
            .await
            .expect_err("no such key"),
        session
            .swipe_once("UP".to_string(), None)
            .await
            .expect_err("no such direction"),
    ] {
        let (code, cause, hint, detail) = read(err);
        assert_eq!(
            (code, cause.as_str(), hint),
            (None, "flow", None),
            "{detail}"
        );
        checked += 1;
    }
    assert_eq!(checked, 2);
    assert_eq!(asked.methods(), ["POST /session/open"]);
}
