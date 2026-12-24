//! A tap by id that touched nothing is read by what the runner's last look
//! saw: an element seen and not hittable is `NOT_VISIBLE`; a time that ran
//! out before any look was read is `SCREEN_NOT_READ`; nothing seen, or a
//! runner that does not say, is `ELEMENT_NOT_FOUND` as before.

use std::time::Duration;

use smix_driver::binding::BindingDriver;
use smix_driver::{Driver, IosDriver};
use smix_error::FailureCode;
use smix_runner_client::HttpRunnerClient;
use smix_selector_resolver::failure::WhyUntouched;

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

const RAN_OUT_SEEING: &str =
    r#"{"ok":false,"lookedMs":19100,"seen":"not-hittable","timeRanOut":true}"#;
const RAN_OUT_UNSEEN: &str = r#"{"ok":false,"lookedMs":19100,"seen":"nothing","timeRanOut":true}"#;

#[tokio::test]
async fn ios_time_that_ran_out_is_said_and_not_called_not_hittable() {
    let failure = ios(RAN_OUT_SEEING).await;
    assert_eq!(failure.code, FailureCode::NotVisible);
    assert_eq!(
        failure.message,
        "tap_by_id: saw id=\"arrive-press\", nothing pressed: the time past the bound ran out \
         after 19100 ms"
    );
    let failure = ios(RAN_OUT_UNSEEN).await;
    assert_eq!(failure.code, FailureCode::ElementNotFound);
    assert_eq!(
        failure.message,
        "tap_by_id: element not found — id=\"arrive-press\"; the time past the bound ran out \
         after 19100 ms"
    );
    let hint = failure.hint.unwrap_or_default();
    assert!(!hint.contains("spelling"), "{hint}");
    assert!(hint.contains("longer timeout"), "{hint}");
}

#[tokio::test]
async fn a_binding_tap_whose_time_ran_out_says_so() {
    let failure = BindingDriver::new(answering(RAN_OUT_SEEING))
        .tap_by_id("arrive-press", Duration::from_secs(5))
        .await
        .expect_err("nothing pressed");
    assert_eq!(failure.code, FailureCode::NotVisible);
    assert!(
        failure
            .message
            .contains("nothing pressed: the time past the bound ran out after 19100 ms"),
        "{}",
        failure.message
    );
}

const RAN_OUT_UNREAD: &str = r#"{"ok":false,"lookedMs":19100,"timeRanOut":true}"#;

#[tokio::test]
async fn a_time_run_out_before_any_look_was_read_is_not_read_and_not_not_found() {
    let failure = ios(RAN_OUT_UNREAD).await;
    assert_eq!(failure.code, FailureCode::ScreenNotRead);
    assert_eq!(
        failure.message,
        "tap_by_id: could not tell whether id=\"arrive-press\" is there, nothing pressed: the \
         time past the bound ran out after 19100 ms before a look was read"
    );
    let failure = BindingDriver::new(answering(RAN_OUT_UNREAD))
        .tap_by_id("arrive-press", Duration::from_secs(5))
        .await
        .expect_err("nothing was read");
    assert_eq!(failure.code, FailureCode::ScreenNotRead);
}

#[tokio::test]
async fn a_binding_tap_whose_last_read_look_found_nothing_answers_false_when_time_ran_out() {
    let tapped = BindingDriver::new(answering(RAN_OUT_UNSEEN))
        .tap_by_id("arrive-press", Duration::from_secs(5))
        .await
        .expect("an answer");
    assert!(!tapped);
}

#[tokio::test]
async fn an_android_tap_whose_limit_ran_out_says_it_saw_the_element_and_pressed_nothing() {
    let body = r#"{"ok":false,"id":"arrive-press","path":"none","saw_node":true,"saw_action_click":true,"lookedMs":28075,"seen":"not-hittable","timeRanOut":true}"#;
    let failure = smix_driver::AndroidDriver::new(HttpRunnerClient::new(answering(body)))
        .tap_by_id("arrive-press", Duration::ZERO)
        .await
        .expect_err("nothing pressed");
    assert_eq!(failure.code, FailureCode::NotVisible);
    assert_eq!(
        failure.message,
        "tap_by_id: saw id=\"arrive-press\", nothing pressed: the time past the bound ran out \
         after 28075 ms"
    );
    let missed = r#"{"ok":false,"id":"arrive-press","path":"none","saw_node":false,"saw_action_click":false,"lookedMs":50}"#;
    // the runner's look is over before the tree is read: by then it may be there
    for (at, why) in [
        (vec![], WhyUntouched::NotThere),
        (vec![100], WhyUntouched::NotThere),
        (vec![900], WhyUntouched::OffScreen),
        // of two with the id, one is on the screen
        (vec![100, 900], WhyUntouched::NotThere),
    ] {
        let node = |raw: &str, y: i32, h: i32, children: Vec<serde_json::Value>| {
            serde_json::json!({
                "rawType": raw, "identifier": "arrive-press", "enabled": true, "selected": false,
                "hasFocus": false, "visible": true,
                "bounds": {"x": 0, "y": y, "w": 400, "h": h}, "children": children
            })
        };
        let buttons = at.iter().map(|y| node("button", *y, 40, vec![])).collect();
        let mut screen = node("application", 0, 800, buttons);
        screen["identifier"] = serde_json::Value::Null;
        let (port, _) = runner(
            &[
                ("/tap-by-id", Answer::new("200 OK", missed)),
                ("/tree", Answer::new("200 OK", screen.to_string())),
            ],
            Answer::new("404 Not Found", ""),
        );
        let failure = smix_driver::AndroidDriver::new(HttpRunnerClient::new(port))
            .tap_by_id("arrive-press", Duration::ZERO)
            .await
            .expect_err("not pressed");
        assert_eq!(failure.code, FailureCode::ElementNotFound, "{at:?}");
        let off = failure.message.contains("off the screen");
        assert_eq!(off, why == WhyUntouched::OffScreen, "{}", failure.message);
        assert_eq!(failure.untouched.map(|u| u.why), Some(why), "{at:?}");
    }
}

const STILL_MOVING: &str = r#"{"ok":false,"lookedMs":5012,"scroll":{"rounds":8,"swipes":8,"ms":4344},"settleMs":2000,"seen":"not-hittable","stillMoving":true}"#;
const SWIPED_AND_OUT_OF_REACH: &str = r#"{"ok":false,"lookedMs":5012,"scroll":{"rounds":8,"swipes":8,"ms":4344},"seen":"not-hittable"}"#;

#[tokio::test]
async fn a_target_still_moving_when_the_looks_end_is_not_said_to_be_off_the_screen() {
    let failure = ios(STILL_MOVING).await;
    assert_eq!(failure.code, FailureCode::NotVisible);
    assert_eq!(
        failure.message,
        "tap_by_id: saw id=\"arrive-press\", nothing pressed: it was still moving after 5012 ms, \
         from 8 scroll rounds"
    );
    let hint = failure.hint.unwrap_or_default();
    assert!(!hint.contains("off the screen"), "{hint}");
    assert!(!hint.contains("covers"), "{hint}");
    assert!(hint.contains("longer timeout"), "{hint}");

    let binding = BindingDriver::new(answering(STILL_MOVING))
        .tap_by_id("arrive-press", Duration::from_secs(5))
        .await
        .expect_err("nothing pressed");
    assert_eq!(binding.code, FailureCode::NotVisible);
    assert!(
        binding.message.contains("still moving"),
        "{}",
        binding.message
    );
}

#[tokio::test]
async fn a_runner_that_does_not_say_still_moving_reads_as_before() {
    let failure = ios(SWIPED_AND_OUT_OF_REACH).await;
    assert_eq!(
        failure.message,
        "tap_by_id: saw id=\"arrive-press\", not hittable after 5012 ms, still off the screen or \
         covered after 8 scroll rounds"
    );
}
