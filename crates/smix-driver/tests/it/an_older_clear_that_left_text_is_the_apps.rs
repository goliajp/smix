//! An Android runner from before the clear said `error` answers a clear
//! that left text with `status` and the count `held` alone. That answer is
//! the field's, as a newer runner's `field_not_empty` is: the app's
//! failure naming what remains, and nothing typed after it. The same word
//! with `held: -1` counted nothing, and is the runner's refusal.

use smix_driver::settle::Settle;
use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, TypedAsk};
use smix_error::{Cause, FailureCode};
use smix_selector::{Selector, True};

use super::a_fill_whose_field_is_absent_types_nothing::{asked, base, count};
use crate::plain_runner::{Answer, runner};

async fn fill_after(
    clear: serde_json::Value,
) -> (
    Vec<(String, serde_json::Value)>,
    Result<(), (FailureCode, Cause, Option<usize>, String)>,
) {
    let r = runner(
        &[
            ("/clear-text", Answer::new("200 OK", clear.to_string())),
            (
                "/input-text",
                Answer::new(
                    "200 OK",
                    serde_json::json!({"ok": true, "readOutcome": "matched", "masked": false,
                                       "typedLength": 3, "beforeLength": 0, "heldLength": 3})
                    .to_string(),
                ),
            ),
        ],
        Answer::new("404 Not Found", ""),
    );
    let mut d = AndroidDriver::new(HttpRunnerClient::with_base(base(&r)));
    d.set_settle(Settle::new(std::time::Duration::ZERO, 1));
    let focused = Selector::Focused {
        focused: True(true),
    };
    let got = d
        .fill(&focused, "abc", &TypedAsk::default(), None, true)
        .await
        .map(|_| ())
        .map_err(|e| {
            let remains = e.typed.as_ref().and_then(|t| t.remains()).map(|h| h.chars);
            (e.code, e.cause, remains, e.message)
        });
    (asked(&r), got)
}

#[tokio::test]
async fn an_older_clear_that_left_text_fails_as_the_apps_naming_what_remains() {
    let older = serde_json::json!({"ok": false, "status": "field_not_empty", "method": "key-events", "held": 3});
    let (log, got) = fill_after(older).await;
    let (code, cause, remains, message) = got.expect_err("the field was left holding text");
    assert_eq!(
        (code, cause),
        (FailureCode::AssertionFailed, Cause::App),
        "{message}"
    );
    assert_eq!(remains, Some(3), "{message}");
    assert!(
        message.contains("still held") && message.contains("3"),
        "{message}"
    );
    assert_eq!(
        (count(&log, "/clear-text"), count(&log, "/input-text")),
        (1, 0)
    );

    // the pair: the same older runner's emptied field is typed into
    let emptied =
        serde_json::json!({"ok": true, "status": "ok", "method": "key-events", "held": 0});
    let (log, got) = fill_after(emptied).await;
    got.expect("typed after an empty clear");
    assert_eq!(
        (count(&log, "/clear-text"), count(&log, "/input-text")),
        (1, 1)
    );
}

#[tokio::test]
async fn an_older_clear_that_found_no_field_is_not_blamed_on_the_app() {
    // `held: -1` is the runner saying it found no field to count: the word in `status` is about nothing
    let none_found = serde_json::json!({"ok": false, "status": "field_not_empty", "held": -1});
    let (log, got) = fill_after(none_found).await;
    let (code, cause, remains, message) = got.expect_err("the clear was refused");
    assert_eq!(code, FailureCode::DriverError, "{message}");
    assert_ne!(cause, Cause::App, "{message}");
    assert_eq!(remains, None, "{message}");
    assert!(!message.contains("still held"), "{message}");
    assert_eq!(
        (count(&log, "/clear-text"), count(&log, "/input-text")),
        (1, 0)
    );
}
