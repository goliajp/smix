use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{ClearRead, FocusJudged, FocusNotJudged, Platform, ReadOutcome, TypedAsk};

use crate::a_fill_whose_field_is_absent_types_nothing::{asked, count, text};
use crate::text_tap_fixture::*;

const LOOK: Duration = Duration::ZERO;
const NOT_SEEN: &str = "what the tap matched was not in the runner's view of the screen after the tap, so it was not checked that the focus was in { text=\"Email\" }";
const NO_FOCUS: &str = "no element held the keyboard focus when the runner looked after the tap, so it was not checked that the focus was in { text=\"Email\" }";
const NO_WORD: &str = "the runner did not say that the keyboard focus was in { text=\"Email\" }, so it was not checked";
const MAY: &str = "the keys may have been sent";
const OLDER: &str = "the runner on this port is older than this smix: replace it with \
     `smix runner down --device <device>`, then `smix runner up --device <device> --app <bundle-id>` \
     (with `--platform android` for an Android device that is not registered)";

fn unread(reason: &str) -> Value {
    json!({"ok": true, "readOutcome": "unread", "unreadBecause": reason})
}

fn differs() -> Value {
    json!({"ok": false, "error": "text_did_not_land", "readOutcome": "differs",
        "typedLength": 6, "beforeLength": 0, "heldLength": 1, "heldText": "x"})
}

#[tokio::test]
async fn no_reading_of_a_field_whose_focus_was_not_judged_stands_as_the_fields() {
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
        // this tree's runners refuse where no node carries what was tapped,
        // and where no element holds the focus
        let older = format!("; {OLDER}");
        for mut body in [matched(), unread("read_failed"), differs()] {
            let outcome = body["readOutcome"].as_str().unwrap().to_string();
            body["focusJudged"] = word.into();
            let route = route(platform, false);
            let r = stand_in(&view, &field, &[(route, ok(body))]);
            let result = driver(platform, &r)
                .fill_for(&selector, "abcdef", &TypedAsk::default(), None, false, LOOK)
                .await;
            let typed = match outcome.as_str() {
                "matched" | "differs" => {
                    let typed =
                        result.expect("the keys went out and nothing is known of the field");
                    assert_eq!(typed.read_outcome(), ReadOutcome::Unread);
                    assert_eq!(typed.unread_because(), Some("focus_not_judged"));
                    assert_eq!(typed.after(), None);
                    let why = format!("{sentence}; {MAY}{older}");
                    assert_eq!(typed.why(), Some(why.as_str()));
                    assert_eq!(typed.warning(), typed.why());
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
            .clear(&selector, &smix_driver::TypedAsk::default(), None, LOOK)
            .await
            .unwrap();
        assert_eq!(clear.focus_judged, Some(judged));
        let why = format!("{sentence}; {MAY}{older}");
        assert_eq!(
            clear.after,
            ClearRead::Unread {
                reason: "focus_not_judged".into(),
                why: why.clone(),
            }
        );
        assert_eq!(clear.warning, Some(why));
        assert_eq!(clear.before.unwrap().chars, 7);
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
            None,
            Some(FocusNotJudged::NoPositiveWord),
        ),
        (Platform::Ios, Some("inBox"), Some(FocusJudged::InBox), None),
        (
            Platform::Android,
            Some("inBox"),
            Some(FocusJudged::InBox),
            None,
        ),
        (
            Platform::Android,
            Some("boxHoldsNoField"),
            Some(FocusJudged::BoxHoldsNoField),
            Some(FocusNotJudged::NoPositiveWord),
        ),
    ] {
        for mut body in [matched(), unread("no_value")] {
            let reads_back = body["readOutcome"] == "matched";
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
                d.clear(&selector, &smix_driver::TypedAsk::default(), None, LOOK)
                    .await
                    .unwrap()
                    .focus_judged,
                judged
            );
            let read = d
                .fill_for(&selector, "abcdef", &TypedAsk::default(), None, false, LOOK)
                .await
                .unwrap();
            assert_eq!(read.focus_judged(), judged);
            assert_eq!(read.focus_not_judged(), note);
            // a place was sent, so nothing read without a judgement stands
            let unjudged = note == Some(FocusNotJudged::NoPositiveWord);
            let sentence = NO_WORD;
            // an answer with no word is put down to an older runner, and so
            // is a box with no field under it, which a runner of this smix refuses
            let older = if word.is_none() || word == Some("boxHoldsNoField") {
                format!("; {OLDER}")
            } else {
                String::new()
            };
            if reads_back {
                let outcome = if unjudged {
                    ReadOutcome::Unread
                } else {
                    ReadOutcome::Matched
                };
                assert_eq!(read.read_outcome(), outcome);
                let why = unjudged.then(|| format!("{sentence}; {MAY}{older}"));
                assert_eq!(read.why(), why.as_deref());
                assert_eq!(read.warning(), why.as_deref());
            } else {
                let reason = "the field has no value the runner can read";
                let want =
                    note.map_or_else(|| reason.to_string(), |_| format!("{sentence}; {reason}"));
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
                let bounds = field.bounds;
                if platform == Platform::Ios {
                    // where the field is after the tap, its centre: the one place there is
                    let centre = json!({"point": [
                        (bounds.x + bounds.w / 2.0) / 400.0,
                        (bounds.y + bounds.h / 2.0) / 800.0
                    ]});
                    assert_eq!(req["tapped"], centre, "{req:?}");
                    assert!(req.contains_key("focusBoundMs"), "{req:?}");
                } else {
                    assert!(
                        !req.contains_key("tapped") && !req.contains_key("focusBoundMs"),
                        "{req:?}"
                    );
                }
                if platform == Platform::Android {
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
        assert_eq!(body["tapped"]["label"], "Email");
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
        // the answer to a named field has no word for the focus either
        let note = (selector == id("email")).then_some(FocusNotJudged::NoPositiveWord);
        assert_eq!(read.focus_not_judged(), note);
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
