//! An iOS fill or clear names its target to the runner by where the field
//! is, beside what names it, so a field with no name and a fill in
//! key-events mode are judged as every other one is.

use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{ClearRead, FocusJudged, Platform, ReadOutcome, TypedAsk};
use smix_screen::{A11yNode, Rect};

use crate::a_fill_whose_field_is_absent_types_nothing::{Runner, asked, count, text};
use crate::plain_runner::{Answer, runner};
use crate::text_tap_fixture::*;

const LOOK: Duration = Duration::ZERO;
const TAP: &str = "/tap-at-norm-coord";
const OLD_TEXT: &str = "old text may remain in the field";
const OLDER: &str = "the runner on this port is older than this smix: replace it with \
     `smix runner down --device <device>`, then `smix runner up --device <device> --app <bundle-id>` \
     (with `--platform android` for an Android device that is not registered)";

/// A field with no identifier and no label, found by its words.
fn nameless(bounds: Rect) -> A11yNode {
    let mut field = field(None);
    field.identifier = None;
    field.label = None;
    field.text = Some("Email".into());
    field.bounds = bounds;
    field
}

fn centre(r: Rect) -> Value {
    json!([(r.x + r.w / 2.0) / 400.0, (r.y + r.h / 2.0) / 800.0])
}

/// A runner whose tree shows `before` for the first `looks` readings and
/// `after` from then on.
fn moving(looks: usize, before: &A11yNode, after: &A11yNode, typed: (&str, Value)) -> Runner {
    let tree = |t: &A11yNode| Answer::new("200 OK", serde_json::to_string(t).unwrap());
    let mut paths: Vec<(&str, Answer)> = vec![("/tree", tree(before)); looks];
    paths.push(("/tree", tree(after)));
    paths.push((
        "/display",
        ok(json!({"width": 400, "height": 800, "pixelsPerPoint": 1.0})),
    ));
    paths.push((
        TAP,
        ok(
            json!({"ok": true, "complete": true, "chain": [{"identifier": "", "label": "",
            "frame": FIELD}]}),
        ),
    ));
    paths.push((typed.0, ok(typed.1)));
    runner(&paths, Answer::new("404 Not Found", ""))
}

fn body_of<'a>(requests: &'a [(String, Value)], route: &str) -> &'a Value {
    assert_eq!(count(requests, route), 1, "{requests:?}");
    &requests.iter().find(|(p, _)| p == route).unwrap().1
}

/// How many trees an iOS fill reads before its tap, on a screen that holds still.
async fn looks_before_the_tap(view: &A11yNode, field: &A11yNode) -> usize {
    let r = stand_in(view, field, &[("/fill", ok(matched()))]);
    driver(Platform::Ios, &r)
        .fill_for(
            &text("Email"),
            "abcdef",
            &TypedAsk::default(),
            None,
            false,
            LOOK,
        )
        .await
        .unwrap();
    let requests = asked(&r);
    let tap = requests.iter().position(|(p, _)| p == TAP).unwrap();
    count(&requests[..tap], "/tree")
}

#[tokio::test]
async fn a_field_with_no_name_is_named_by_its_place_read_once_more_after_the_tap() {
    let field = nameless(FIELD);
    let view = screen(vec![field.clone()]);
    let looks = looks_before_the_tap(&view, &field).await;
    assert!(looks >= 1);
    let moved = Rect { y: 200.0, ..FIELD };
    // read again, the field now has a name: that name goes with its place
    let mut named = nameless(moved);
    named.identifier = Some("email".into());
    let mut walked = 0;
    for (after, sent_as) in [
        (
            screen(vec![nameless(moved)]),
            json!({"point": centre(moved)}),
        ),
        (
            screen(vec![named]),
            json!({"identifier": "email", "point": centre(moved)}),
        ),
        // not found again: the place of the tap is sent
        (screen(vec![]), Value::Null),
    ] {
        for clear in [false, true] {
            let route = route(Platform::Ios, clear);
            let answer = if clear { cleared() } else { matched() };
            let r = moving(looks, &view, &after, (route, answer));
            let d = driver(Platform::Ios, &r);
            let outcome = if clear {
                let cleared = d
                    .clear(&text("Email"), &TypedAsk::default(), None, LOOK)
                    .await
                    .unwrap();
                assert_eq!(cleared.after, ClearRead::Matched);
                cleared.focus_judged
            } else {
                let read = d
                    .fill_for(
                        &text("Email"),
                        "abcdef",
                        &TypedAsk::default(),
                        None,
                        false,
                        LOOK,
                    )
                    .await
                    .unwrap();
                assert_eq!(read.read_outcome(), ReadOutcome::Matched);
                read.focus_judged()
            };
            assert_eq!(outcome, Some(FocusJudged::In));
            let requests = asked(&r);
            let tap = requests.iter().position(|(p, _)| p == TAP).unwrap();
            assert_eq!(count(&requests[tap + 1..], "/tree"), 1, "{requests:?}");
            let tapped_at = &requests[tap].1;
            let sent_as = if sent_as.is_null() {
                json!({"point": [tapped_at["nx"], tapped_at["ny"]]})
            } else {
                sent_as.clone()
            };
            let sent = &body_of(&requests, route)["tapped"];
            assert_eq!(*sent, sent_as, "{requests:?}");
            walked += 1;
        }
    }
    assert_eq!(walked, 6);
}

#[tokio::test]
async fn a_field_with_no_name_read_without_a_judgement_is_unread() {
    let field = nameless(FIELD);
    let view = screen(vec![field.clone()]);
    for word in [None, Some("noFocusSeen"), Some("tappedNotSeen")] {
        let with = |mut body: Value| {
            body.as_object_mut().unwrap().remove("focusJudged");
            if let Some(word) = word {
                body["focusJudged"] = word.into();
            }
            body
        };
        let r = stand_in(
            &view,
            &field,
            &[
                ("/fill", ok(with(matched()))),
                ("/clear", ok(with(cleared()))),
            ],
        );
        let d = driver(Platform::Ios, &r);
        let read = d
            .fill_for(
                &text("Email"),
                "abcdef",
                &TypedAsk::default(),
                None,
                false,
                LOOK,
            )
            .await
            .unwrap();
        assert_eq!(read.read_outcome(), ReadOutcome::Unread, "{word:?}");
        assert_eq!(read.unread_because(), Some("focus_not_judged"));
        assert!(read.warning().unwrap().ends_with(OLDER), "{word:?}");
        let cleared = d
            .clear(&text("Email"), &TypedAsk::default(), None, LOOK)
            .await
            .unwrap();
        let ClearRead::Unread { reason, why } = &cleared.after else {
            panic!("{word:?}: {cleared:?}");
        };
        assert_eq!(reason, "focus_not_judged");
        assert!(why.ends_with(OLDER), "{why}");
    }
}

/// What iOS answers in key-events mode when its look did not see the focus
/// in the field, and what a stand-in that says the field matched answers.
fn not_seen(word: &str, clear: bool, runner_s: bool) -> Value {
    let mut body = match (clear, runner_s) {
        (false, true) => json!({"ok": true, "readOutcome": "unread",
            "unreadBecause": "focus_not_judged", "saw": "typed", "typedLength": 6}),
        (true, true) => json!({"ok": true, "readOutcome": "unread",
            "unreadBecause": "focus_not_judged", "saw": "cleared", "clears": 1}),
        (false, false) => matched(),
        (true, false) => cleared(),
    };
    body["focusJudged"] = word.into();
    body
}

#[tokio::test]
async fn a_fill_or_clear_in_key_events_mode_names_its_target_and_is_unread_unless_judged() {
    let named = field(None);
    let unnamed = nameless(FIELD);
    let mut walked = 0;
    for (field, selector) in [(&named, id("email")), (&unnamed, text("Email"))] {
        let view = screen(vec![field.clone()]);
        for per_call in [true, false] {
            for word in ["elsewhere", "tappedNotSeen", "noFocusSeen"] {
                for runner_s in [true, false] {
                    let r = stand_in(
                        &view,
                        field,
                        &[
                            ("/fill", ok(not_seen(word, false, runner_s))),
                            ("/clear", ok(not_seen(word, true, runner_s))),
                        ],
                    );
                    let mut d = driver(Platform::Ios, &r);
                    let ask = TypedAsk {
                        key_events: per_call,
                        ..TypedAsk::default()
                    };
                    d.set_force_key_events(!per_call);
                    let read = d
                        .fill_for(&selector, "abcdef", &ask, None, false, LOOK)
                        .await
                        .expect("the flag never refuses");
                    assert_eq!(read.read_outcome(), ReadOutcome::Unread, "{word}");
                    assert_eq!(read.unread_because(), Some("focus_not_judged"));
                    assert_eq!(read.focus_judged(), FocusJudged::of_wire(word));
                    let warning = read.warning().unwrap();
                    assert!(warning.contains("--force-key-events"), "{warning}");
                    assert!(warning.ends_with(OLD_TEXT), "{warning}");
                    let cleared = d.clear(&selector, &ask, None, LOOK).await.unwrap();
                    let ClearRead::Unread { reason, why } = &cleared.after else {
                        panic!("{word}: {cleared:?}");
                    };
                    assert_eq!(reason, "focus_not_judged");
                    assert!(why.ends_with(OLD_TEXT), "{why}");
                    let requests = asked(&r);
                    let modes = r.1.modes();
                    for route in ["/fill", "/clear"] {
                        let at = requests.iter().position(|(p, _)| p == route).unwrap();
                        assert!(requests[at].1["tapped"]["point"].is_array(), "{requests:?}");
                        assert_eq!(modes[at].as_deref(), Some("key-events"));
                    }
                    walked += 1;
                }
            }
        }
    }
    assert_eq!(walked, 24);
}

#[tokio::test]
async fn an_older_runner_that_refuses_a_place_says_it_must_be_brought_up_again() {
    let field = nameless(FIELD);
    let view = screen(vec![field.clone()]);
    let refusal = Answer::new(
        "400 Bad Request",
        json!({"ok": false, "error": "bad_request",
            "reason": "tapped names no identifier and no label"})
        .to_string(),
    );
    for clear in [false, true] {
        let route = route(Platform::Ios, clear);
        let r = stand_in(&view, &field, &[(route, refusal.clone())]);
        let d = driver(Platform::Ios, &r);
        let e = if clear {
            d.clear(&text("Email"), &TypedAsk::default(), None, LOOK)
                .await
                .expect_err("nothing was cleared")
        } else {
            d.fill_for(
                &text("Email"),
                "abcdef",
                &TypedAsk::default(),
                None,
                false,
                LOOK,
            )
            .await
            .expect_err("nothing was typed")
        };
        assert!(
            e.message.contains(
                "the runner is older than this smix and cannot judge a field with no name"
            ),
            "{}",
            e.message
        );
        assert_eq!(e.hint.as_deref(), Some(OLDER));
        assert_eq!(count(&asked(&r), route), 1);
    }
}
