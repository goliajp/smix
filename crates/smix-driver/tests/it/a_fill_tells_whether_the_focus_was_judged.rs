use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{FocusJudged, FocusNotJudged, Platform, ReadOutcome, TypedAsk};

use crate::a_fill_whose_field_is_absent_types_nothing::{asked, count, text};
use crate::text_tap_fixture::*;

const LOOK: Duration = Duration::ZERO;
const NOT_SEEN: &str = "what the tap matched was not in the runner's view of the screen after the tap, so it was not checked that the focus was in { text=\"Email\" }";
const NO_FOCUS: &str = "no element held the keyboard focus when the runner looked after the tap, so it was not checked that the focus was in { text=\"Email\" }";
const NAMELESS: &str = "{ text=\"Email\" } matched an element with no identifier, no label and no words of its own to find it by, so it was not checked that the keyboard focus was in it";

fn unread(reason: &str) -> Value {
    json!({"ok": true, "readOutcome": "unread", "unreadBecause": reason})
}

fn differs() -> Value {
    json!({"ok": false, "error": "text_did_not_land", "readOutcome": "differs",
        "typedLength": 6, "beforeLength": 0, "heldLength": 1, "heldText": "x"})
}

#[tokio::test]
async fn the_note_and_the_wire_word_follow_each_of_the_three_readings() {
    let field = field(None);
    let selector = text("Email");
    let view = screen(vec![field.clone()]);
    for (platform, word, note, judged, sentence) in [
        (
            Platform::Ios,
            "noFocusSeen",
            FocusNotJudged::NoFocusSeen,
            FocusJudged::NoFocusSeen,
            NO_FOCUS,
        ),
        (
            Platform::Ios,
            "tappedNotSeen",
            FocusNotJudged::TappedNotSeen,
            FocusJudged::TappedNotSeen,
            NOT_SEEN,
        ),
        (
            Platform::Android,
            "tappedNotSeen",
            FocusNotJudged::TappedNotSeen,
            FocusJudged::TappedNotSeen,
            NOT_SEEN,
        ),
    ] {
        for mut body in [matched(), unread("read_failed"), differs()] {
            let outcome = body["readOutcome"].as_str().unwrap().to_string();
            body["focusJudged"] = word.into();
            let route = route(platform, false);
            let r = stand_in(&view, &field, &[(route, ok(body))]);
            let result = driver(platform, &r)
                .fill_for(&selector, "abcdef", &TypedAsk::default(), None, false, LOOK)
                .await;
            let typed = match outcome.as_str() {
                "matched" => {
                    let typed = result.expect("matched");
                    assert_eq!(typed.read_outcome(), ReadOutcome::Matched);
                    assert_eq!(typed.why(), None);
                    assert_eq!(typed.warning(), Some(sentence));
                    typed
                }
                "unread" => {
                    let typed = result.expect("unread");
                    assert_eq!(typed.read_outcome(), ReadOutcome::Unread);
                    assert_eq!(typed.warning(), None);
                    assert_eq!(
                        typed.why().unwrap(),
                        format!("{sentence}; the field could not be read")
                    );
                    typed
                }
                "differs" => {
                    let e = result.expect_err("differs");
                    assert!(
                        e.message.ends_with(&format!(" [{sentence}]")),
                        "{}",
                        e.message
                    );
                    let typed = e.typed.expect("a reading in the failure");
                    assert_eq!(typed.after().unwrap().text.as_deref(), Some("x"));
                    typed
                }
                _ => unreachable!(),
            };
            assert_eq!(typed.focus_not_judged(), Some(note));
            assert_eq!(typed.focus_judged(), Some(judged));
            assert_eq!(serde_json::to_value(typed).unwrap()["focusJudged"], word);
            assert_eq!(count(&asked(&r), route), 1);
        }
        let route = route(platform, true);
        let mut body = cleared();
        body["focusJudged"] = word.into();
        let r = stand_in(&view, &field, &[(route, ok(body))]);
        let clear = driver(platform, &r)
            .clear(&selector, None, LOOK)
            .await
            .unwrap();
        assert_eq!(clear.focus_judged, Some(judged));
        assert_eq!(count(&asked(&r), route), 1);
    }
}

#[tokio::test]
async fn a_field_with_no_identity_relies_on_the_focus_read_without_sending_its_own_words() {
    let mut field = field(None);
    field.identifier = None;
    field.label = None;
    field.placeholder_value = Some("Email".into());
    field.text = Some("Email".into());
    let selector = text("Email");
    let view = screen(vec![field.clone()]);
    for (platform, word, judged, note) in [
        (
            Platform::Ios,
            None,
            FocusJudged::TappedNotSent,
            Some(FocusNotJudged::NothingToNameIt),
        ),
        (Platform::Android, Some("inBox"), FocusJudged::InBox, None),
        (
            Platform::Android,
            Some("boxHoldsNoField"),
            FocusJudged::BoxHoldsNoField,
            Some(FocusNotJudged::NothingToNameIt),
        ),
    ] {
        for mut body in [matched(), unread("no_value")] {
            let mut clear = cleared();
            for answer in [&mut body, &mut clear] {
                let json = answer.as_object_mut().unwrap();
                json.remove("focusJudged");
                if let Some(word) = word {
                    json.insert("focusJudged".into(), word.into());
                }
            }
            let r = stand_in(
                &view,
                &field,
                &[
                    (route(platform, false), ok(body)),
                    (route(platform, true), ok(clear)),
                ],
            );
            let d = driver(platform, &r);
            assert_eq!(
                d.clear(&selector, None, LOOK).await.unwrap().focus_judged,
                Some(judged)
            );
            let read = d
                .fill_for(&selector, "abcdef", &TypedAsk::default(), None, false, LOOK)
                .await
                .unwrap();
            assert_eq!(read.focus_judged(), Some(judged));
            assert_eq!(read.focus_not_judged(), note);
            if read.read_outcome() == ReadOutcome::Matched {
                assert_eq!(read.why(), None);
                assert_eq!(read.warning(), note.map(|_| NAMELESS));
            } else {
                let reason = "the field has no value the runner can read";
                let want =
                    note.map_or_else(|| reason.to_string(), |_| format!("{NAMELESS}; {reason}"));
                assert_eq!(read.why(), Some(want.as_str()));
                assert_eq!(read.warning(), None);
            }
            let requests = asked(&r);
            assert_eq!(count(&requests, "/tap-at-norm-coord"), 2, "{requests:?}");
            for clear in [false, true] {
                let p = route(platform, clear);
                assert_eq!(count(&requests, p), 1, "{requests:?}");
                let req = requests
                    .iter()
                    .find(|(route, _)| route == p)
                    .unwrap()
                    .1
                    .as_object()
                    .unwrap();
                assert!(
                    !req.contains_key("tapped") && !req.contains_key("focusBoundMs"),
                    "{req:?}"
                );
                if platform == Platform::Android {
                    let bounds = field.bounds;
                    assert_eq!(
                        req["focusRect"],
                        json!([
                            bounds.x / 400.0,
                            bounds.y / 800.0,
                            bounds.w / 400.0,
                            bounds.h / 800.0
                        ])
                    );
                }
            }
        }
    }
    field.label = Some("Email".into());
    let view = screen(vec![field.clone()]);
    for platform in BOTH {
        let p = route(platform, false);
        let r = stand_in(&view, &field, &[(p, ok(matched()))]);
        let read = driver(platform, &r)
            .fill_for(&selector, "abcdef", &TypedAsk::default(), None, false, LOOK)
            .await
            .unwrap();
        assert_eq!(read.focus_judged(), Some(FocusJudged::In));
        assert_eq!(read.focus_not_judged(), None);
        assert_eq!(read.warning(), None);
        let requests = asked(&r);
        assert_eq!(count(&requests, p), 1, "{requests:?}");
        let body = &requests.iter().find(|(route, _)| route == p).unwrap().1;
        assert_eq!(body["tapped"], json!({"label": "Email"}));
    }
}

#[tokio::test]
async fn the_runner_can_leave_the_field_unread_or_predate_reading_it() {
    let field = field(None);
    let view = screen(vec![field.clone()]);
    for (platform, selector, body) in [
        (Platform::Ios, focused(), json!({"ok": true})),
        (Platform::Ios, id("email"), json!({"ok": true})),
        (Platform::Ios, focused(), unread("no_value")),
        (Platform::Ios, focused(), unread("field_left")),
        (Platform::Ios, focused(), unread("focus_moved")),
        (Platform::Ios, focused(), unread("read_failed")),
        (Platform::Ios, focused(), unread("still_changing")),
        (Platform::Ios, focused(), unread("same_as_placeholder")),
        (
            Platform::Android,
            focused(),
            json!({"ok":true,"status":"field_left","readBack":"unread","readOutcome":"unread","unreadBecause":"field_left","lastReadLength":4,"beforeLength":2}),
        ),
    ] {
        let old = body.get("readOutcome").is_none();
        let reason = body
            .get("unreadBecause")
            .and_then(Value::as_str)
            .map(String::from);
        let route = route(platform, false);
        let r = stand_in(&view, &field, &[(route, ok(body))]);
        let read = driver(platform, &r)
            .fill_for(&selector, "abcdef", &TypedAsk::default(), None, false, LOOK)
            .await
            .unwrap();
        assert_eq!(read.read_outcome(), ReadOutcome::Unread);
        assert_eq!(read.unread_because(), reason.as_deref());
        assert!(!read.why().unwrap().is_empty());
        assert_eq!(read.focus_judged(), None);
        assert_eq!(read.focus_not_judged(), None);
        let requests = asked(&r);
        assert_eq!(count(&requests, route), 1, "{requests:?}");
        assert_eq!(read.warning().is_some(), old);
        if old {
            assert!(read.warning().unwrap().contains("older than this smix"));
            assert_eq!((read.before(), read.after()), (None, None));
            let req = &requests.iter().find(|(p, _)| p == route).unwrap().1;
            let named = selector == id("email");
            assert_eq!(req.get("tapped").is_some(), named);
        }
        if platform == Platform::Android {
            assert_eq!(read.before().unwrap().chars, 2);
            assert_eq!(read.after(), None);
        }
    }
}
