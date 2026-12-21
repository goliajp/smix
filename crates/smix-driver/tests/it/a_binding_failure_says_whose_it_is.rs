//! What the language bindings hand their caller for a failed runner call:
//! the error's own words, the code the CLI gives the same error and whose
//! failure it is, never a sentence alone.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use smix_driver::binding::{BindingDriver, RunnerTransportError};
use smix_error::{Cause, FailureCode};
use smix_input::KeyName;
use smix_runner_wire::typed::TypedAsk;

use crate::a_route_the_runner_lacks_is_explained::apple_health;
use crate::plain_runner::{Answer, runner};

const OURS: &str = env!("CARGO_PKG_VERSION");

#[tokio::test]
async fn input_without_a_focused_field_is_an_element_failure_without_secret_text() {
    const PRIVATE_DIAGNOSTIC: &str = "ONLY THE FIXTURE KNOWS THIS";
    const EXPECTED_READ: &str = "FORMATTED CONTENT";
    let body = serde_json::json!({
        "error": "no_focused_field", "windows": [],
        "message": format!("no field under a dialog for {PRIVATE_DIAGNOSTIC} to read {EXPECTED_READ}"),
    });
    let (port, asked) = runner(
        &[(
            "/input-text",
            Answer::new("500 Internal Server Error", body.to_string()),
        )],
        Answer::new("404 Not Found", ""),
    );
    let driver = BindingDriver::new(port);
    for secret in [false, true] {
        let ask = TypedAsk {
            secret,
            reads: Some(EXPECTED_READ.to_lowercase()),
            ..TypedAsk::default()
        };
        let failed = driver
            .input_text(&PRIVATE_DIAGNOSTIC.to_lowercase(), &ask, Some("email"))
            .await
            .expect_err("no field held the keyboard focus");
        assert_eq!(failed.code, FailureCode::ElementNotFound);
        assert_eq!(failed.cause, FailureCode::ElementNotFound.usual_cause());
        assert_eq!(failed.message.contains(PRIVATE_DIAGNOSTIC), !secret);
        assert_eq!(failed.message.contains(EXPECTED_READ), !secret);
        assert!(failed.message.contains("under a dialog"));
        assert!(
            failed
                .hint
                .as_ref()
                .is_none_or(|hint| !hint.contains(PRIVATE_DIAGNOSTIC))
        );
    }
    assert_eq!(asked.methods(), vec!["POST /input-text"; 2]);
}

/// A connection refused: nothing listens on port 1 of loopback.
async fn connect_refused() -> reqwest::Error {
    reqwest::Client::new()
        .get("http://127.0.0.1:1/tree")
        .send()
        .await
        .expect_err("nothing listens on port 1")
}

/// A body that is not JSON, read as JSON.
async fn not_json() -> reqwest::Error {
    let (port, _asked) = runner(&[], Answer::new("200 OK", "not json"));
    reqwest::Client::new()
        .get(format!("http://127.0.0.1:{port}/tree"))
        .send()
        .await
        .expect("an answer")
        .json::<serde_json::Value>()
        .await
        .expect_err("the body is not JSON")
}

/// The variants of the error, read off the enum's definition: one per line
/// at the first indentation that starts with a capital letter.
fn variants_in_the_source() -> Vec<String> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../smix-runner-client/src/transport_error.rs");
    let text = std::fs::read_to_string(path).expect("the error's source");
    let body = text
        .split("pub enum RunnerTransportError {\n")
        .nth(1)
        .expect("the enum")
        .split("\n}\n")
        .next()
        .expect("its end");
    body.lines()
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|l| {
            let end = l
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(l.len());
            l[..end].to_string()
        })
        .collect()
}

/// One error of each variant, with the code and cause it is handed on with.
async fn one_of_each() -> Vec<(RunnerTransportError, FailureCode, Cause)> {
    let endpoint = || "/press-key".to_string();
    vec![
        (
            RunnerTransportError::FetchFailed {
                endpoint: endpoint(),
                source: connect_refused().await,
            },
            FailureCode::DriverError,
            Cause::Host,
        ),
        (
            RunnerTransportError::SentWithoutAnswer {
                endpoint: endpoint(),
                source: connect_refused().await,
            },
            FailureCode::DriverError,
            Cause::Unknown,
        ),
        (
            RunnerTransportError::OutlastsTheRunner {
                endpoint: endpoint(),
                wait: Duration::from_secs(90),
                limit: Duration::from_secs(60),
            },
            FailureCode::DriverError,
            Cause::Flow,
        ),
        (
            RunnerTransportError::NoAnswerWithin {
                endpoint: "/keyboard-state".to_string(),
                tries: 3,
                each: Duration::from_secs(51),
            },
            FailureCode::DriverError,
            Cause::Host,
        ),
        (
            RunnerTransportError::NonSuccessStatus {
                endpoint: endpoint(),
                status: 500,
                body: "boom".to_string(),
            },
            FailureCode::DriverError,
            Cause::Smix,
        ),
        (
            RunnerTransportError::NonJsonBody {
                endpoint: endpoint(),
                source: not_json().await,
            },
            FailureCode::DriverError,
            Cause::Smix,
        ),
        (
            RunnerTransportError::MalformedBody {
                endpoint: endpoint(),
                detail: "missing field `ok`".to_string(),
            },
            FailureCode::DriverError,
            Cause::Smix,
        ),
        (
            RunnerTransportError::Unreachable {
                endpoint: endpoint(),
                message: "connection refused".to_string(),
            },
            FailureCode::DriverError,
            Cause::Host,
        ),
        (
            RunnerTransportError::Preflight {
                source: Arc::new(std::io::Error::other("another runner")),
            },
            FailureCode::DriverError,
            Cause::Smix,
        ),
        (
            RunnerTransportError::Refused {
                endpoint: endpoint(),
                saw: None,
            },
            FailureCode::DriverError,
            Cause::Smix,
        ),
        (
            RunnerTransportError::AppUnavailable {
                endpoint: endpoint(),
                target: Some("com.example.app".to_string()),
                reason: None,
                category: Some("not-running".to_string()),
                hint: Some("launch it again".to_string()),
            },
            FailureCode::AppNotRunning,
            Cause::App,
        ),
        (
            RunnerTransportError::RunnerDegraded {
                window: 5,
                non_success_recent: 4,
                last_endpoint: endpoint(),
                last_error: "status 500".to_string(),
            },
            FailureCode::DriverError,
            Cause::Smix,
        ),
        (
            RunnerTransportError::RunnerDied {
                last_seen_ms: 12,
                last_error: "connection refused".to_string(),
            },
            FailureCode::DriverError,
            Cause::Host,
        ),
        (
            RunnerTransportError::RefusedNaming {
                endpoint: endpoint(),
                kind: "keyboard_did_not_close".to_string(),
                saw: "a keyboard".to_string(),
            },
            FailureCode::DriverError,
            Cause::Unknown,
        ),
    ]
}

#[tokio::test]
async fn every_runner_error_is_handed_on_with_its_code_and_cause() {
    let (port, asked) = runner(&[], Answer::new("404 Not Found", ""));
    let driver = BindingDriver::new(port);
    let mut seen = Vec::new();
    for (e, code, cause) in one_of_each().await {
        let variant = e.variant();
        let words = e.to_string();
        let failure = driver.failure(e).await;
        assert_eq!(
            (failure.message, failure.code, failure.cause),
            (words, code, cause),
            "{variant}"
        );
        seen.push(variant.to_string());
    }
    // none of these says the route is absent, so the runner is not asked
    assert_eq!(asked.methods(), Vec::<String>::new());
    let mut defined = variants_in_the_source();
    defined.sort();
    seen.sort();
    assert_eq!(seen, defined, "one error of each variant");
    assert_eq!(seen.len(), 14);
}

/// The binding's key path asks the runner what it is, as the iOS driver
/// does, and names the version it found.
#[tokio::test]
async fn a_key_the_runner_has_no_route_for_names_the_runner() {
    let (port, asked) = runner(
        &[("/health", apple_health("26.16.0"))],
        Answer::new("404 Not Found", ""),
    );
    let failure = BindingDriver::new(port)
        .press_key(KeyName::Return)
        .await
        .expect_err("no /press-key route");
    assert_eq!(
        (failure.code, failure.cause),
        (FailureCode::DriverError, Cause::Smix)
    );
    assert_eq!(
        failure.hint.as_deref(),
        Some(
            format!(
                "the runner answered that it has no `/press-key` route: the answer its server \
                 gives for a path, or a method on a path, that it does not serve. Its `/health` \
                 says it is runner 26.16.0; this smix is {OURS}. Bring up the runner this smix \
                 ships: `smix runner down --device <device>`, then `smix runner up --device \
                 <device> --app <bundle-id>` (with `--platform android` for an Android device \
                 that is not registered), and run the step again."
            )
            .as_str()
        )
    );
    let health = asked
        .methods()
        .iter()
        .filter(|m| *m == "GET /health")
        .count();
    assert_eq!(health, 1, "{:?}", asked.methods());
}

/// Any other call is read the same way, in its own words.
#[tokio::test]
async fn a_call_the_runner_has_no_route_for_names_the_runner() {
    let (port, asked) = runner(
        &[("/health", apple_health(OURS))],
        Answer::new("404 Not Found", ""),
    );
    let driver = BindingDriver::new(port);
    let failure = driver
        .told(driver.tap_by_id("save", Duration::ZERO).await)
        .await
        .expect_err("no /tap-by-id route");
    assert_eq!(failure.message, "runner /tap-by-id returned status 404: ");
    assert_eq!(
        (failure.code, failure.cause),
        (FailureCode::DriverError, Cause::Smix)
    );
    assert!(
        failure
            .hint
            .as_deref()
            .is_some_and(|h| h.ends_with(&format!(
                "Its `/health` says it is runner {OURS}, the same version as this smix: this \
             runner build does not serve `/tap-by-id`."
            ))),
        "{:?}",
        failure.hint
    );
    assert_eq!(asked.methods(), ["POST /tap-by-id", "GET /health"]);
}
