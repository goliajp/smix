//! A tap by id that touched nothing is read by what the runner's last look
//! saw: an element seen and not hittable is `NOT_VISIBLE`; nothing seen, or
//! a runner that does not say, is `ELEMENT_NOT_FOUND` as before.

use std::time::Duration;

use smix_driver::IosDriver;
use smix_driver::binding::BindingDriver;
use smix_error::FailureCode;
use smix_runner_client::HttpRunnerClient;

use crate::plain_runner::{Answer, runner};

const NOT_HITTABLE: &str =
    r#"{"ok":false,"lookedMs":5012,"scroll":{"rounds":0,"swipes":0,"ms":3},"seen":"not-hittable"}"#;
const NOTHING: &str = r#"{"ok":false,"lookedMs":5012,"seen":"nothing"}"#;
const UNSAID: &str = r#"{"ok":false,"lookedMs":12,"scroll":{"rounds":0,"swipes":0,"ms":28}}"#;

fn answering(body: &str) -> u16 {
    runner(
        &[("/tap-by-id", Answer::new("200 OK", body))],
        Answer::new("404 Not Found", ""),
    )
    .0
}

async fn ios(body: &str) -> smix_selector_resolver::failure::ExpectationFailure {
    IosDriver::new(HttpRunnerClient::new(answering(body)))
        .tap_by_id("arrive-press", Duration::from_secs(5))
        .await
        .expect_err("nothing was touched")
}

#[tokio::test]
async fn ios_a_target_seen_and_not_hittable_is_not_visible() {
    let failure = ios(NOT_HITTABLE).await;
    assert_eq!(failure.code, FailureCode::NotVisible);
    assert_eq!(
        failure.message,
        "tap_by_id: saw id=\"arrive-press\", not hittable after 5012 ms"
    );
    assert!(
        !failure
            .hint
            .clone()
            .unwrap_or_default()
            .contains("spelling"),
        "{:?}",
        failure.hint
    );
}

#[tokio::test]
async fn ios_nothing_seen_or_nothing_said_is_not_found_as_before() {
    for body in [NOTHING, UNSAID] {
        let failure = ios(body).await;
        assert_eq!(failure.code, FailureCode::ElementNotFound, "{body}");
        assert_eq!(
            failure.message, "tap_by_id: element not found — id=\"arrive-press\"",
            "{body}"
        );
        assert_eq!(
            failure.hint.as_deref(),
            Some(
                "runner XCUIQuery returned no match; check id spelling or wait for screen to settle"
            ),
            "{body}"
        );
    }
}

#[tokio::test]
async fn a_binding_tap_on_a_target_seen_and_not_hittable_fails_not_visible() {
    let failure = BindingDriver::new(answering(NOT_HITTABLE))
        .tap_by_id("arrive-press", Duration::from_secs(5))
        .await
        .expect_err("not hittable");
    assert_eq!(failure.code, FailureCode::NotVisible);
    assert!(
        failure
            .message
            .contains("saw id=\"arrive-press\", not hittable after 5012 ms"),
        "{}",
        failure.message
    );
}

#[tokio::test]
async fn a_binding_tap_on_nothing_seen_or_nothing_said_answers_false_as_before() {
    for body in [NOTHING, UNSAID] {
        let tapped = BindingDriver::new(answering(body))
            .tap_by_id("arrive-press", Duration::from_secs(5))
            .await
            .expect("an answer");
        assert!(!tapped, "{body}");
    }
}
