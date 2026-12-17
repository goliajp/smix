//! Android's `/input-text` refuses before any key when no field holds the
//! focus. For a fill that named its field, that field was tapped and did
//! not take the focus; a fill of the focused field tapped nothing.

use std::time::Duration;

use serde_json::json;
use smix_driver::{Platform, TypedAsk};
use smix_error::{Cause, FailureCode};
use smix_selector::Selector;
use smix_selector_resolver::failure::ExpectationFailure;

use crate::a_fill_says_what_its_clear_did::{android, failed, sent};
use crate::text_tap_fixture::*;

const SAW: &str = "no editable field had focus after 6000ms. the windows on screen, top first";
const TAPPED: &str = "{ id=\"email\" } was tapped and did not take keyboard focus, so nothing was \
                      typed: ";
const EMPTIED: &str = ". The field was emptied first: it held 7 characters";

async fn refused(
    selector: &Selector,
    secret: bool,
    clear_first: bool,
) -> (ExpectationFailure, (usize, usize)) {
    let view = screen(vec![field(None)]);
    let no_focus = json!({"error": "no_focused_field", "message": SAW, "windows": []});
    let r = android(&view, cleared(), failed(no_focus));
    let ask = TypedAsk {
        secret,
        ..TypedAsk::default()
    };
    let e = driver(Platform::Android, &r)
        .fill_for(selector, "abcdef", &ask, None, clear_first, Duration::ZERO)
        .await
        .expect_err("refused before any key");
    (e, sent(&r))
}

#[tokio::test]
async fn a_named_fill_with_no_focused_field_says_the_field_took_no_focus() {
    for secret in [false, true] {
        let (e, sent) = refused(&id("email"), secret, false).await;
        assert_eq!(e.message, format!("{TAPPED}{SAW}"), "secret {secret}");
        assert_eq!(
            (e.code, e.cause),
            (FailureCode::ElementNotFound, Cause::Unknown)
        );
        assert_eq!(e.selector, Some(id("email")));
        assert!(e.typed.is_none());
        assert_eq!(sent, (0, 1));
        let hint = e.hint.unwrap();
        assert!(hint.ends_with("still loading."), "{hint}");
        // the screen can show a secret in a field that does not mask it
        assert_eq!(e.visible_elements.is_empty(), secret, "secret {secret}");
    }
}

#[tokio::test]
async fn a_named_fill_refused_after_its_clear_says_the_field_was_emptied() {
    for secret in [false, true] {
        let (e, sent) = refused(&id("email"), secret, true).await;
        assert_eq!(
            e.message,
            format!("{TAPPED}{SAW}{EMPTIED}"),
            "secret {secret}"
        );
        assert_eq!(e.code, FailureCode::ElementNotFound);
        assert_eq!(sent, (1, 1));
        let typed = e.typed.expect("what the clear did");
        assert_eq!(typed.before().unwrap().chars, 7);
        assert_eq!(typed.clears(), Some(1));
        assert_eq!(e.typed_verb.as_deref(), Some("fill"));
        assert_eq!(e.visible_elements.is_empty(), secret, "secret {secret}");
    }
}

#[tokio::test]
async fn a_fill_of_the_focused_field_tapped_nothing() {
    for clear_first in [false, true] {
        let (e, _) = refused(&focused(), false, clear_first).await;
        assert_eq!(e.code, FailureCode::ElementNotFound);
        assert!(
            e.message.starts_with("AndroidDriver::fill: "),
            "{}",
            e.message
        );
        assert_eq!(e.message.matches("was tapped").count(), 0, "{}", e.message);
    }
}
