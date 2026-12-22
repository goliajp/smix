//! A fill aimed at a place taps it and names the place to the runner as its
//! target: iOS as a point, Android as a box of no size. The runner's
//! judgement of the focus decides the reading, as it does for a named field.

use serde_json::{Value, json};
use smix_driver::{Entry, FocusJudged, PlaceTap, Platform, ReadOutcome, TypedAsk};
use smix_error::FailureCode;

use crate::a_fill_says_what_its_clear_did::{android, failed, sent};
use crate::a_fill_whose_field_is_absent_types_nothing::{asked, count};
use crate::text_tap_fixture::*;

const AT: (f64, f64) = (0.25, 0.5);
const TAP: &str = "/tap-at-norm-coord";

/// What `platform`'s fill request names as its target.
fn target(platform: Platform, body: &Value) -> Value {
    match platform {
        Platform::Ios => {
            assert!(body.get("focusRect").is_none(), "{body}");
            body["tapped"].clone()
        }
        _ => {
            assert!(body.get("tapped").is_none(), "{body}");
            body["focusRect"].clone()
        }
    }
}

fn sent_as(platform: Platform) -> Value {
    match platform {
        Platform::Ios => json!({"point": [AT.0, AT.1]}),
        _ => json!([AT.0, AT.1, 0.0, 0.0]),
    }
}

fn with_word(word: Option<&str>) -> Value {
    let mut body = matched();
    body.as_object_mut().unwrap().remove("focusJudged");
    if let Some(word) = word {
        body["focusJudged"] = word.into();
    }
    body
}

#[tokio::test]
async fn a_place_is_tapped_and_sent_as_the_target() {
    let view = screen(vec![field(None)]);
    let mut walked = 0;
    for platform in BOTH {
        let fill = route(platform, false);
        let r = stand_in(&view, &field(None), &[(fill, ok(with_word(Some("inBox"))))]);
        let read = driver(platform, &r)
            .fill_at(
                AT,
                "abcdef",
                &TypedAsk::default(),
                false,
                Entry::Type,
                PlaceTap::Make,
            )
            .await
            .unwrap();
        assert_eq!(read.read_outcome(), ReadOutcome::Matched, "{platform:?}");
        assert_eq!(read.focus_judged(), Some(FocusJudged::InBox));
        let requests = asked(&r);
        assert_eq!(count(&requests, TAP), 1, "{requests:?}");
        assert_eq!(count(&requests, fill), 1, "{requests:?}");
        let tap = requests.iter().position(|(p, _)| p == TAP).unwrap();
        let typed = requests.iter().position(|(p, _)| p == fill).unwrap();
        assert!(tap < typed, "{requests:?}");
        assert_eq!(
            (requests[tap].1["nx"].clone(), requests[tap].1["ny"].clone()),
            (json!(AT.0), json!(AT.1))
        );
        assert_eq!(target(platform, &requests[typed].1), sent_as(platform));
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn a_place_the_caller_tapped_is_sent_without_a_second_tap() {
    let view = screen(vec![field(None)]);
    let mut walked = 0;
    for platform in BOTH {
        let fill = route(platform, false);
        let r = stand_in(&view, &field(None), &[(fill, ok(with_word(Some("inBox"))))]);
        let read = driver(platform, &r)
            .fill_at(
                AT,
                "abcdef",
                &TypedAsk::default(),
                false,
                Entry::Type,
                PlaceTap::Made,
            )
            .await
            .unwrap();
        assert_eq!(read.read_outcome(), ReadOutcome::Matched, "{platform:?}");
        let requests = asked(&r);
        assert_eq!(count(&requests, TAP), 0, "{requests:?}");
        assert_eq!(count(&requests, fill), 1, "{requests:?}");
        let typed = requests.iter().find(|(p, _)| p == fill).unwrap();
        assert_eq!(target(platform, &typed.1), sent_as(platform));
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn the_focus_elsewhere_refuses_and_nothing_else_is_typed() {
    let view = screen(vec![field(None)]);
    let mut walked = 0;
    for platform in BOTH {
        let fill = route(platform, false);
        let r = stand_in(&view, &field(None), &[(fill, ok(refused(true)))]);
        let e = driver(platform, &r)
            .fill_at(
                AT,
                "abcdef",
                &TypedAsk::default(),
                false,
                Entry::Type,
                PlaceTap::Make,
            )
            .await
            .expect_err("the focus was in another field");
        assert_eq!(e.code, FailureCode::ElementNotFound, "{platform:?}: {e}");
        assert!(e.focus.is_some(), "{platform:?}: {e:?}");
        assert!(e.typed.is_none(), "{platform:?}: {e:?}");
        assert_eq!(count(&asked(&r), fill), 1);
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn a_match_without_a_judgement_of_the_place_is_unread() {
    let view = screen(vec![field(None)]);
    let mut walked = 0;
    for platform in BOTH {
        for word in [None, Some("tappedNotSeen"), Some("sideways")] {
            let fill = route(platform, false);
            let r = stand_in(&view, &field(None), &[(fill, ok(with_word(word)))]);
            let read = driver(platform, &r)
                .fill_at(
                    AT,
                    "abcdef",
                    &TypedAsk::default(),
                    false,
                    Entry::Type,
                    PlaceTap::Make,
                )
                .await
                .unwrap();
            assert_eq!(
                read.read_outcome(),
                ReadOutcome::Unread,
                "{platform:?} {word:?}"
            );
            assert_eq!(read.unread_because(), Some("focus_not_judged"));
            assert_eq!(count(&asked(&r), fill), 1, "the text is sent once");
            walked += 1;
        }
    }
    assert_eq!(walked, 6);
}

#[tokio::test]
async fn android_sets_text_at_a_place_by_the_set_form_with_the_place_as_its_target() {
    let view = screen(vec![field(None)]);
    let mut walked = 0;
    for (entry, method) in [(Entry::Set, "setText"), (Entry::Type, "type")] {
        let answer = ok(with_word(Some("inBox")));
        let r = stand_in(&view, &field(None), &[("/input-text", answer)]);
        let read = driver(Platform::Android, &r)
            .fill_at(
                AT,
                "abcdef",
                &TypedAsk::default(),
                false,
                entry,
                PlaceTap::Make,
            )
            .await
            .unwrap();
        assert_eq!(read.read_outcome(), ReadOutcome::Matched, "{entry:?}");
        let requests = asked(&r);
        assert_eq!(count(&requests, TAP), 1, "{requests:?}");
        assert_eq!(count(&requests, "/input-text"), 1, "{requests:?}");
        let (_, body) = requests.iter().find(|(p, _)| p == "/input-text").unwrap();
        assert_eq!(body["method"], method, "{body}");
        assert_eq!(body["text"], "abcdef", "{body}");
        assert_eq!(
            target(Platform::Android, body),
            sent_as(Platform::Android),
            "{entry:?}"
        );
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn ios_refuses_to_set_text_at_a_place_before_it_taps() {
    let view = screen(vec![field(None)]);
    let r = stand_in(&view, &field(None), &[]);
    let e = driver(Platform::Ios, &r)
        .fill_at(
            AT,
            "abcdef",
            &TypedAsk::default(),
            false,
            Entry::Set,
            PlaceTap::Make,
        )
        .await
        .expect_err("iOS has no set");
    assert_eq!(e.message, smix_input::platform_refusal::TYPED_ONLY);
    assert!(asked(&r).is_empty(), "{:?}", asked(&r));
}

#[tokio::test]
async fn an_android_place_that_took_no_focus_says_it_was_tapped() {
    let view = screen(vec![field(None)]);
    let saw = "no editable field had focus after 6000ms";
    let no_focus = json!({"error": "no_focused_field", "message": saw, "windows": []});
    let r = android(&view, cleared(), failed(no_focus));
    let e = driver(Platform::Android, &r)
        .fill_at(
            AT,
            "abcdef",
            &TypedAsk::default(),
            false,
            Entry::Type,
            PlaceTap::Make,
        )
        .await
        .expect_err("refused before any key");
    assert!(
        e.message
            .contains("was tapped and did not take keyboard focus"),
        "{e}"
    );
    assert!(e.message.ends_with(saw), "{e}");
    assert_eq!(e.code, FailureCode::ElementNotFound);
    assert!(e.typed.is_none(), "{e:?}");
    assert_eq!(sent(&r), (0, 1));
}

/// The `/fill` body an iOS fill at [`AT`] that asks to clear first sends
/// with `ask`.
async fn ios_place_fill_body(ask: &TypedAsk) -> Value {
    let view = screen(vec![field(None)]);
    let fill = route(Platform::Ios, false);
    let r = stand_in(&view, &field(None), &[(fill, ok(with_word(Some("inBox"))))]);
    let _ = driver(Platform::Ios, &r)
        .fill_at(AT, "abcdef", ask, true, Entry::Type, PlaceTap::Made)
        .await;
    let requests = asked(&r);
    assert_eq!(count(&requests, fill), 1, "{requests:?}");
    requests.into_iter().find(|(p, _)| p == fill).unwrap().1
}

#[tokio::test]
async fn an_ios_place_fill_clears_first_unless_keys_are_forced() {
    // what it sent before keys forced at a place stopped clearing
    let unforced = json!({"clearBoundMs": 2000, "clearFirst": true, "focusBoundMs": 6000,
        "readBoundMs": 3000, "readIntervalMs": 100, "selector": {"focused": true},
        "tapped": {"point": [0.25, 0.5]}, "text": "abcdef", "typingFrequency": 10});
    assert_eq!(ios_place_fill_body(&TypedAsk::default()).await, unforced);
    let forced = TypedAsk {
        key_events: true,
        ..TypedAsk::default()
    };
    let mut appended = unforced;
    appended["clearFirst"] = false.into();
    assert_eq!(ios_place_fill_body(&forced).await, appended);
}
