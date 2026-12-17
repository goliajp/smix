//! A clear says what the field held before it and whether it was read
//! empty after: `Matched` only where the runner counted nothing left, and
//! unread, with the reason, where it did not read the field. A field
//! counted as still holding text is a failure and no result.

use smix_driver::{
    AndroidDriver, ClearRead, Cleared, Driver, HttpRunnerClient, SimctlDriver, TargetLook,
};
use smix_error::FailureCode;
use smix_selector::{Selector, True};
use smix_selector_resolver::failure::ExpectationFailure;

use super::a_fill_whose_field_is_absent_types_nothing::base;
use crate::plain_runner::{Answer, runner};

const PLATFORMS: [&str; 2] = ["ios", "android"];

/// What clearing the focused field on `platform` gives when its runner
/// answers `body`.
async fn cleared(platform: &str, body: &serde_json::Value) -> Result<Cleared, ExpectationFailure> {
    let ok = Answer::new("200 OK", body.to_string());
    let r = runner(
        &[("/clear", ok.clone()), ("/clear-text", ok)],
        Answer::new("404 Not Found", ""),
    );
    let client = HttpRunnerClient::with_base(base(&r));
    let driver: Box<dyn Driver> = match platform {
        "ios" => Box::new(SimctlDriver::new(client)),
        _ => Box::new(AndroidDriver::new(client)),
    };
    let focused = Selector::Focused {
        focused: True(true),
    };
    driver
        .clear(
            &focused,
            &smix_driver::TypedAsk::default(),
            None,
            TargetLook::usual(),
        )
        .await
}

#[tokio::test]
async fn a_field_counted_empty_is_matched_and_one_not_read_is_not() {
    let empty = serde_json::json!({"ok": true, "beforeLength": 3, "heldLength": 0, "held": 0});
    let silent = serde_json::json!({"ok": true, "beforeLength": 3});
    let unread = serde_json::json!({"ok": true, "readOutcome": "unread",
        "unreadBecause": "field_left", "beforeLength": 3});
    for platform in PLATFORMS {
        let got = cleared(platform, &empty).await.expect("cleared");
        assert_eq!(got.before.map(|h| h.chars), Some(3), "{platform}");
        assert_eq!(got.after, ClearRead::Matched, "{platform}");

        for (body, word) in [(&silent, "no_reading"), (&unread, "field_left")] {
            let got = cleared(platform, body).await.expect("the clear was sent");
            assert_eq!(got.before.map(|h| h.chars), Some(3), "{platform} {word}");
            match got.after {
                ClearRead::Unread { reason, why } => {
                    assert_eq!(reason, word, "{platform}");
                    assert!(!why.is_empty(), "{platform} {word}");
                }
                ClearRead::Matched => panic!("{platform} {word}: nothing was read, and it matched"),
            }
        }
    }
}

#[tokio::test]
async fn a_field_counted_as_holding_text_after_the_clear_fails_with_both_counts() {
    let left = serde_json::json!({"ok": false, "status": "field_not_empty",
        "error": "field_not_empty", "held": 2, "beforeLength": 3, "remainsLength": 2,
        "clears": 2, "masked": false});
    // the count stands against an `ok` that says otherwise
    let counted = serde_json::json!({"ok": true, "held": 2, "beforeLength": 3});
    for platform in PLATFORMS {
        for body in [&left, &counted] {
            let e = cleared(platform, body).await.expect_err("text was left");
            assert_eq!(e.code, FailureCode::AssertionFailed, "{platform} {body}");
            let typed = e.typed.expect("the reading");
            let counts = (typed.before(), typed.remains());
            assert_eq!(
                (counts.0.map(|h| h.chars), counts.1.map(|h| h.chars)),
                (Some(3), Some(2)),
                "{platform} {body}"
            );
        }
    }
}
