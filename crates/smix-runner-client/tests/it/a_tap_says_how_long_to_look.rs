//! A tap tells the runner how long to go on looking for its target, and the
//! host waits for that long and for what follows.

use std::time::Duration;

use crate::plain_runner::{Answer, Asked, runner};
use serde_json::json;
use smix_runner_client::route_limits::{
    SCROLL_INTO_VIEW_MS, SERVER_HANDLER_TIMEOUT_MS, wait_for_request,
};
use smix_runner_client::{HttpRunnerClient, RunnerTransportError, TapMode};
use smix_selector::{Modifiers, Pattern, Selector};

fn answering(path: &str, body: &str) -> (HttpRunnerClient, Asked) {
    let (port, asked) = runner(
        &[(path, Answer::new("200 OK", body))],
        Answer::new("404 Not Found", ""),
    );
    (
        HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}")),
        asked,
    )
}

fn ok() -> Selector {
    Selector::Text {
        text: Pattern::text("OK"),
        modifiers: Modifiers::default(),
    }
}

fn sent(asked: &Asked) -> Vec<(String, serde_json::Value)> {
    asked.lock().expect("log").clone()
}

#[tokio::test]
async fn a_tap_by_id_sends_its_bound_in_milliseconds() {
    let (client, asked) = answering("/tap-by-id", r#"{"ok":true}"#);
    client
        .tap_by_id_within("x", Duration::from_millis(700))
        .await
        .expect("answered");
    assert_eq!(
        sent(&asked),
        [("/tap-by-id".into(), json!({"id": "x", "lookBoundMs": 700}))]
    );
}

#[tokio::test]
async fn a_tap_sends_a_bound_of_zero_as_zero() {
    let (client, asked) = answering("/tap", r#"{"ok":true}"#);
    client
        .tap_within(&ok(), TapMode::Resolve, None, Duration::ZERO)
        .await
        .expect("answered");
    assert_eq!(
        sent(&asked),
        [(
            "/tap".into(),
            json!({"selector": {"text": "OK"}, "mode": "resolve", "lookBoundMs": 0})
        )]
    );
}

#[tokio::test]
async fn a_tap_by_id_given_no_bound_names_none() {
    let (client, asked) = answering("/tap-by-id", r#"{"ok":true}"#);
    assert!(client.tap_by_id("x").await.expect("answered"));
    assert_eq!(sent(&asked), [("/tap-by-id".into(), json!({"id": "x"}))]);
}

#[tokio::test]
async fn what_the_runner_says_of_its_look_is_read() {
    let (client, _) = answering(
        "/tap-by-id",
        r#"{"ok":true,"lookedMs":412,"scroll":{"rounds":8,"swipes":11,"ms":9000},"settleMs":310}"#,
    );
    let said = client
        .tap_by_id_within("x", Duration::from_secs(5))
        .await
        .expect("answered");
    assert_eq!(said.looked_ms, Some(412));
    assert_eq!(said.settle_ms, Some(310));
    let scroll = said.scroll.expect("the swipes");
    assert_eq!((scroll.rounds, scroll.swipes, scroll.ms), (8, 11, 9_000));
}

#[tokio::test]
async fn a_runner_that_says_nothing_of_its_look_leaves_it_unknown() {
    // an older Android runner's body
    let (client, _) = answering(
        "/tap-by-id",
        r#"{"ok":false,"id":"x","path":"none","saw_node":false,"saw_action_click":false}"#,
    );
    let said = client
        .tap_by_id_within("x", Duration::ZERO)
        .await
        .expect("answered");
    assert!(!said.ok);
    assert_eq!(
        (said.looked_ms, said.scroll, said.settle_ms),
        (None, None, None)
    );
}

#[tokio::test]
async fn a_bound_the_runner_would_cut_off_is_refused_unsent() {
    let (client, asked) = answering("/tap-by-id", r#"{"ok":true}"#);
    // only the part after the look takes this one past the limit
    let bound = Duration::from_millis(SERVER_HANDLER_TIMEOUT_MS)
        - Duration::from_millis(SCROLL_INTO_VIEW_MS)
        - wait_for_request("/tap-by-id", Duration::ZERO, false).expect("fits");
    let by_id = client
        .tap_by_id_within("x", bound)
        .await
        .expect_err("too long");
    // a second short of the limit, which only the time an ios look takes past
    // its bound fills
    let bound = Duration::from_millis(SERVER_HANDLER_TIMEOUT_MS)
        - Duration::from_secs(1)
        - wait_for_request("/tap", Duration::ZERO, false).expect("fits");
    let by_selector = client
        .tap_within(&ok(), TapMode::Resolve, None, bound)
        .await
        .expect_err("too long");
    for err in [by_id, by_selector] {
        assert!(
            matches!(err, RunnerTransportError::OutlastsTheRunner { .. }),
            "{err:?}"
        );
    }
    assert_eq!(sent(&asked), [], "a request was sent");
}

#[tokio::test]
async fn no_bound_past_what_the_android_runner_reads_is_sent() {
    // it reads `lookBoundMs` as a 32-bit integer
    let (client, asked) = answering("/tap-by-id", r#"{"ok":true}"#);
    let past = Duration::from_millis(u64::from(i32::MAX.unsigned_abs()) + 1);
    for bound in [past, Duration::MAX] {
        let by_id = client.tap_by_id_within("x", bound).await.map(|_| ());
        let by_selector = client
            .tap_within(&ok(), TapMode::Resolve, None, bound)
            .await
            .map(|_| ());
        for answer in [by_id, by_selector] {
            assert!(
                matches!(answer, Err(RunnerTransportError::OutlastsTheRunner { .. })),
                "{bound:?}: {answer:?}"
            );
        }
    }
    assert_eq!(sent(&asked), [], "a request was sent");
}
