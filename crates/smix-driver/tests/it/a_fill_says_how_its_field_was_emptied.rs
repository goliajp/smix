//! An Android fill clears in a request of its own, whose answer says by
//! which way the field went empty. The fill's reading carries it, and a
//! text that reads otherwise names the keyboard only after a set.

use serde_json::{Value, json};
use smix_driver::binding::BindingTypedRead;
use smix_driver::{ClearedBy, Platform, ReadOutcome, TypedAsk, TypedRead};
use smix_selector_resolver::failure::ExpectationFailure;

use crate::a_binding_fill_empties_first::android as binding;
use crate::a_fill_says_what_its_clear_did::{android, failed};
use crate::a_fill_whose_field_is_absent_types_nothing::asked;
use crate::plain_runner::Answer;
use crate::text_tap_fixture::*;

const SENTENCE: &str = "The field was cleared by setting its text; a keyboard that has just \
                        started can refuse the first keys typed after that";

fn emptied(method: &str) -> Value {
    let mut clear = cleared();
    clear["method"] = method.into();
    clear["clears"] = usize::from(method != "already-empty").into();
    clear
}

fn typed(outcome: &str, method: &str) -> Value {
    let mut body = matched();
    body["method"] = method.into();
    if outcome == "differs" {
        body["ok"] = false.into();
        body["readOutcome"] = outcome.into();
        body["error"] = "text_did_not_land".into();
        body["heldLength"] = 5.into();
        body["heldText"] = "bcdef".into();
    }
    body
}

async fn fill(clear: Value, typing: Answer, reads: bool) -> Result<TypedRead, ExpectationFailure> {
    let view = screen(vec![field(None)]);
    let r = android(&view, clear, typing);
    let ask = TypedAsk {
        reads: reads.then(|| "abcdef".to_string()),
        ..TypedAsk::default()
    };
    driver(Platform::Android, &r)
        .fill_for(
            &id("email"),
            "abcdef",
            &ask,
            None,
            true,
            std::time::Duration::ZERO,
        )
        .await
}

#[tokio::test]
async fn a_fill_carries_the_way_its_field_went_empty() {
    for (word, by) in [
        ("select-delete", Some(ClearedBy::SelectDelete)),
        ("set-text", Some(ClearedBy::SetText)),
        ("key-events", Some(ClearedBy::KeyEvents)),
        ("already-empty", Some(ClearedBy::AlreadyEmpty)),
        ("sideways", None),
    ] {
        let read = fill(emptied(word), ok(typed("matched", "type")), true)
            .await
            .expect("typed");
        assert_eq!(read.read_outcome(), ReadOutcome::Matched, "{word}");
        assert_eq!(read.cleared_by(), by, "{word}");
        assert_eq!(
            BindingTypedRead::from(read).cleared_by.as_deref(),
            by.map(ClearedBy::as_str)
        );
        // refused at the typing: the clear had run
        let none = json!({"error": "no_focused_field", "message": "no field"});
        let e = fill(emptied(word), failed(none), false)
            .await
            .expect_err("refused");
        match e.typed {
            Some(read) => assert_eq!(read.cleared_by(), by, "{word}"),
            // nothing was sent to a field that was empty already
            None => assert_eq!(word, "already-empty"),
        }
    }
    // an older runner names no way
    let read = fill(cleared(), ok(matched()), false).await.expect("typed");
    assert_eq!(read.cleared_by(), None);
}

#[tokio::test]
async fn a_text_that_reads_otherwise_names_the_keyboard_only_after_a_set() {
    for (clear, typing, reads, told) in [
        ("set-text", "type", true, true),
        ("select-delete", "type", true, false),
        ("key-events", "type", true, false),
        ("already-empty", "type", true, false),
        // typed without reads, missing keys were typed again
        ("set-text", "type", false, false),
        // a text set on the field went through no keyboard
        ("set-text", "setText", true, false),
    ] {
        let at = format!("{clear} {typing} {reads}");
        let e = fill(emptied(clear), ok(typed("differs", typing)), reads)
            .await
            .expect_err("other text");
        assert_eq!(
            e.message.matches(SENTENCE).count(),
            usize::from(told),
            "{at}: {}",
            e.message
        );
        assert!(e.message.contains("bcdef"), "{at}: {}", e.message);
        let read = e.typed.expect("the reading");
        assert_eq!(read.why().unwrap().contains(SENTENCE), told, "{at}");
        assert_eq!(
            read.cleared_by().map(ClearedBy::as_str),
            Some(clear),
            "{at}"
        );
    }
}

#[tokio::test]
async fn a_field_left_full_says_which_way_was_tried_last() {
    for word in ["select-delete", "set-text"] {
        let full = json!({"ok": false, "status": "field_not_empty", "error": "field_not_empty",
            "method": word, "deletes": 0, "held": 2, "masked": false, "beforeLength": 7,
            "clears": 1, "remainsLength": 2, "remainsText": "xy", "focusJudged": "in"});
        let e = fill(full, ok(matched()), true)
            .await
            .expect_err("left full");
        assert_eq!(e.message.matches(SENTENCE).count(), 0, "{}", e.message);
        let read = e.typed.expect("what is left");
        assert_eq!(read.cleared_by().map(ClearedBy::as_str), Some(word));
    }
}

#[tokio::test]
async fn a_text_set_without_the_keyboard_is_cleared_without_it_too() {
    let view = screen(vec![field(None)]);
    let ask = TypedAsk::default();
    let look = std::time::Duration::ZERO;
    for selector in [id("email"), focused()] {
        for set in [true, false] {
            let r = android(&view, cleared(), ok(matched()));
            let d = driver(Platform::Android, &r);
            if set {
                d.set_text(&selector, "abcdef", &ask, None, true, look)
                    .await
            } else {
                d.fill_for(&selector, "abcdef", &ask, None, true, look)
                    .await
            }
            .expect("filled");
            let sent: Vec<Value> = asked(&r)
                .into_iter()
                .filter(|(path, _)| path == "/clear-text")
                .map(|(_, body)| body)
                .collect();
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0].get("setFirst"), set.then_some(&json!(true)));
        }
    }
}

#[tokio::test]
async fn a_binding_fill_carries_it_too() {
    // with no text, the reading is made of the clear alone
    for sent in ["abcdef", ""] {
        let (d, _) = binding(emptied("select-delete"), ok(typed("matched", "type")));
        let read = d.fill("email", sent, &TypedAsk::default()).await;
        let read = read.expect("filled");
        assert_eq!(read.cleared_by(), Some(ClearedBy::SelectDelete), "{sent:?}");
    }
}
