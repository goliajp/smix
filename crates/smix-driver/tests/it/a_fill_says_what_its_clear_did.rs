//! An Android fill clears in a request of its own. What that request said
//! of the focus, and what it did to the field, is kept in the fill's
//! result; a clear that sent nothing is told from one that lost its field.

use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{ClearRead, FocusJudged, FocusNotJudged, Platform, ReadOutcome, TypedAsk};
use smix_error::{Cause, FailureCode};
use smix_screen::{A11yNode, Rect};
use smix_selector::Selector;

use crate::a_fill_whose_field_is_absent_types_nothing::{Runner, asked, count, text};
use crate::plain_runner::Answer;
use crate::text_tap_fixture::*;

const LOOK: Duration = Duration::ZERO;
const SAW: &str = "the windows on screen, top first: the app's own";

fn android(view: &A11yNode, clear: Value, typed: Answer) -> Runner {
    let land = field(None);
    stand_in(
        view,
        &land,
        &[("/clear-text", ok(clear)), ("/input-text", typed)],
    )
}

fn failed(body: Value) -> Answer {
    Answer::new("500 Internal Server Error", body.to_string())
}

async fn fill(
    r: &Runner,
    selector: &Selector,
    secret: bool,
) -> Result<smix_driver::TypedRead, smix_selector_resolver::failure::ExpectationFailure> {
    let ask = TypedAsk {
        secret,
        ..TypedAsk::default()
    };
    driver(Platform::Android, r)
        .fill_for(selector, "abcdef", &ask, None, true, LOOK)
        .await
}

fn sent(r: &Runner) -> (usize, usize) {
    let requests = asked(r);
    (
        count(&requests, "/clear-text"),
        count(&requests, "/input-text"),
    )
}

#[tokio::test]
async fn a_clear_nobody_judged_leaves_the_fill_unread_whatever_the_typing_said() {
    let view = screen(vec![field(None)]);
    let older = "bring it up again with smix runner up";
    let rows = [
        (None, None, FocusNotJudged::NoPositiveWord, true),
        (
            Some("tappedNotSeen"),
            Some(FocusJudged::TappedNotSeen),
            FocusNotJudged::TappedNotSeen,
            true,
        ),
        (
            Some("boxHoldsNoField"),
            Some(FocusJudged::BoxHoldsNoField),
            FocusNotJudged::NoPositiveWord,
            false,
        ),
        (
            Some("sideways"),
            None,
            FocusNotJudged::NoPositiveWord,
            false,
        ),
    ];
    for (word, judged, note, hinted) in rows {
        let mut clear = cleared();
        match word {
            Some(word) => clear["focusJudged"] = word.into(),
            None => drop(clear.as_object_mut().unwrap().remove("focusJudged")),
        }
        let r = android(&view, clear, ok(matched()));
        let read = fill(&r, &id("email"), false).await.expect("typed");
        assert_eq!(sent(&r), (1, 1), "{word:?}");
        assert_eq!(read.read_outcome(), ReadOutcome::Unread, "{word:?}");
        assert_eq!(read.unread_because(), Some("focus_not_judged"), "{word:?}");
        assert_eq!(read.focus_judged(), judged);
        assert_eq!(read.focus_not_judged(), Some(note));
        assert_eq!(read.before().unwrap().chars, 7);
        assert_eq!(read.after(), None);
        assert_eq!(read.why().unwrap().contains(older), hinted, "{word:?}");
        assert_eq!(read.warning(), read.why());
    }
    // the same from a clear alone, by an older runner with no word for the focus
    let older_clear = json!({"ok": true, "status": "ok", "method": "key-events", "held": 0});
    let r = android(&view, older_clear, ok(matched()));
    let cleared_alone = driver(Platform::Android, &r)
        .clear(&id("email"), &TypedAsk::default(), None, LOOK)
        .await
        .expect("the keys went out");
    let ClearRead::Unread { reason, why } = cleared_alone.after else {
        panic!("an empty field nobody saw the focus in");
    };
    assert_eq!(reason, "focus_not_judged");
    assert!(why.contains(older), "{why}");
    assert_eq!(cleared_alone.warning, Some(why));

    // the pair: both judged
    let r = android(&view, cleared(), ok(matched()));
    let read = fill(&r, &id("email"), false).await.expect("typed");
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
}

fn no_field(deletes: u32, clears: u32) -> Value {
    json!({"ok": false, "status": "no_focused_field", "deletes": deletes, "clears": clears,
        "held": -1, "saw": SAW})
}

#[tokio::test]
async fn a_clear_that_sent_nothing_is_about_the_field_tapped_and_about_nothing_tapped() {
    let view = screen(vec![field(None)]);
    let clear = async |r: &Runner, selector: &Selector| {
        driver(Platform::Android, r)
            .clear(selector, &TypedAsk::default(), None, LOOK)
            .await
            .expect_err("no field to clear")
    };
    let named = id("email");
    let r = android(&view, no_field(0, 0), ok(matched()));
    let e = clear(&r, &named).await;
    assert_eq!(
        e.message,
        format!(
            "{{ id=\"email\" }} was tapped and did not take keyboard focus, so nothing was cleared: {SAW}"
        )
    );
    assert_eq!(e.code, FailureCode::ElementNotFound);
    assert!(!e.hint.unwrap().contains("--force-key-events"));
    assert!(e.typed.is_none());

    let r = android(&view, no_field(0, 0), ok(matched()));
    let e = fill(&r, &named, false).await.expect_err("nothing to clear");
    assert!(
        e.message.contains("so nothing was typed: "),
        "{}",
        e.message
    );
    assert_eq!(sent(&r), (1, 0));

    // nothing was tapped, or keys did go out: the runner's refusal as it was
    for (selector, deletes, clears) in [(&focused(), 0, 0), (&named, 64, 1), (&named, 0, 1)] {
        let r = android(&view, no_field(deletes, clears), ok(matched()));
        let e = clear(&r, selector).await;
        assert_eq!(e.code, FailureCode::DriverError, "{}", e.message);
        assert!(
            e.message.contains(&format!(
                "runner /clear-text refused: no_focused_field — {SAW}"
            )),
            "{}",
            e.message
        );
        assert_eq!(e.message.matches("was tapped").count(), 0, "{}", e.message);
        let hint = e.hint.unwrap_or_default();
        assert!(!hint.contains("older than this smix"), "{hint}");
    }
}

fn lost(word: &str) -> Value {
    json!({"ok": false, "status": word, "method": "key-events", "deletes": 16, "clears": 2,
        "beforeLength": 9, "focusJudged": "in", "saw": "it held hunt when last read"})
}

#[tokio::test]
async fn a_clear_that_lost_its_field_is_unread_and_stops_the_fill() {
    let view = screen(vec![field(None)]);
    for (word, went, own) in [
        (
            "focus_left",
            "before the focus left it",
            "the keyboard focus left the field while it was being cleared",
        ),
        (
            "field_left",
            "before it could be read back",
            "the field could not be read back with the focus in it",
        ),
    ] {
        let r = android(&view, lost(word), ok(matched()));
        let cleared = driver(Platform::Android, &r)
            .clear(&id("email"), &TypedAsk::default(), None, LOOK)
            .await
            .expect("the clear was sent");
        assert_eq!(cleared.before.unwrap().chars, 9);
        assert_eq!(cleared.focus_judged, Some(FocusJudged::In));
        let ClearRead::Unread { reason, why } = cleared.after else {
            panic!("nothing was read empty");
        };
        assert_eq!(
            (reason.as_str(), why.as_str()),
            (word, "it held hunt when last read")
        );

        let r = android(&view, lost(word), ok(matched()));
        let secret = TypedAsk {
            secret: true,
            ..TypedAsk::default()
        };
        let cleared = driver(Platform::Android, &r)
            .clear(&id("email"), &secret, None, LOOK)
            .await
            .expect("the clear was sent");
        let ClearRead::Unread { why, .. } = cleared.after else {
            panic!("nothing was read empty");
        };
        assert_eq!(why, own);

        for (selector, secret) in [
            (id("email"), false),
            (id("email"), true),
            (focused(), false),
        ] {
            let r = android(&view, lost(word), ok(matched()));
            let e = fill(&r, &selector, secret).await.expect_err("stopped");
            let mut want = format!(
                "fill: the field held 9 characters and was cleared 2 time(s) {went}; nothing was typed"
            );
            if !secret {
                want.push_str(": it held hunt when last read");
            }
            assert_eq!(e.message, want);
            assert_eq!(
                (e.code, e.cause),
                (FailureCode::AssertionFailed, Cause::App)
            );
            assert!(e.typed.is_none());
            assert_eq!(sent(&r), (1, 0));
        }
    }
}

#[tokio::test]
async fn a_clear_that_lost_its_field_quotes_nothing_of_a_secret_on_either_platform() {
    let field = field(None);
    let view = screen(vec![field.clone()]);
    for platform in BOTH {
        for secret in [false, true] {
            let r = stand_in(
                &view,
                &field,
                &[(route(platform, true), ok(lost("focus_left")))],
            );
            let ask = TypedAsk {
                secret,
                ..TypedAsk::default()
            };
            let cleared = driver(platform, &r)
                .clear(&id("email"), &ask, None, LOOK)
                .await
                .expect("the clear was sent");
            let said = format!("{cleared:?}");
            assert_eq!(said.contains("hunt"), !secret, "{platform:?} {said}");
        }
    }
}

#[tokio::test]
async fn a_fill_refused_after_its_clear_says_the_field_was_emptied() {
    let view = screen(vec![field(None)]);
    let no_focus = json!({"error": "no_focused_field", "message": SAW});
    for (selector, code) in [
        (id("email"), FailureCode::DriverError),
        (focused(), FailureCode::ElementNotFound),
    ] {
        let r = android(&view, cleared(), failed(no_focus.clone()));
        let e = fill(&r, &selector, false).await.expect_err("refused");
        assert_eq!(e.code, code);
        assert!(
            e.message.ends_with(&format!(
                "{SAW}. The field was emptied first: it held 7 characters"
            )),
            "{}",
            e.message
        );
        let typed = e.typed.expect("what the clear did");
        assert_eq!(typed.before().unwrap().chars, 7);
        assert_eq!(typed.clears(), Some(1));
    }

    // a clear that was not read empty is not called emptied
    let mut unread = cleared();
    for key in ["held", "heldLength"] {
        unread.as_object_mut().unwrap().remove(key);
    }
    let r = android(&view, unread, failed(no_focus.clone()));
    let e = fill(&r, &id("email"), false).await.expect_err("refused");
    assert!(
        e.message
            .ends_with("The field was cleared first and not seen empty: it held 7 characters"),
        "{}",
        e.message
    );

    // read empty, with no word for where the focus was
    let mut unjudged = cleared();
    unjudged.as_object_mut().unwrap().remove("focusJudged");
    let r = android(&view, unjudged, failed(no_focus.clone()));
    let e = fill(&r, &id("email"), false).await.expect_err("refused");
    assert!(
        e.message.ends_with(
            "The field was cleared first and read empty, but the runner did not say the \
             keyboard focus was in the target: it held 7 characters"
        ),
        "{}",
        e.message
    );

    // a field that was empty already had nothing sent to it
    let empty = json!({"ok": true, "status": "ok", "method": "already-empty", "deletes": 0,
        "clears": 0, "held": 0, "beforeLength": 0, "focusJudged": "in"});
    // and a runner from before the clears were counted
    let older = json!({"ok": true, "method": "already-empty", "deletes": 0, "held": 0});
    for empty in [empty, older] {
        for selector in [id("email"), focused()] {
            let r = android(&view, empty.clone(), failed(no_focus.clone()));
            let e = fill(&r, &selector, false).await.expect_err("refused");
            assert_eq!(sent(&r), (1, 1));
            assert!(e.message.ends_with(SAW), "{}", e.message);
            assert!(e.typed.is_none(), "{:?}", e.typed);
        }
    }

    // a runner that broke says nothing of whether the text went in
    let r = android(&view, cleared(), failed(json!({"error": "boom"})));
    let e = fill(&r, &id("email"), false).await.expect_err("broke");
    assert!(!e.message.contains("emptied"), "{}", e.message);
    assert!(e.typed.is_none());
}

fn nameless(y: f64) -> A11yNode {
    let mut field = field(None);
    field.identifier = None;
    field.label = None;
    field.placeholder_value = Some("Email".into());
    field.bounds = Rect { y, ..FIELD };
    field
}

#[tokio::test]
async fn a_field_with_no_name_is_said_to_be_where_it_is_after_the_tap() {
    let before = screen(vec![nameless(600.0)]);
    let mut named = nameless(200.0);
    named.identifier = Some("now-named".into());
    let trees = [
        (screen(vec![nameless(200.0)]), 200.0, None),
        (screen(vec![named]), 200.0, Some("now-named")),
        // not there any more: the place it was tapped at
        (screen(vec![]), 600.0, None),
    ];
    for (after, y, name) in trees {
        let judged = matched();
        let r = stand_in(
            &before,
            &field(None),
            &[
                ("/tree", ok(json!(after))),
                ("/clear-text", ok(cleared())),
                ("/input-text", ok(judged)),
            ],
        );
        let read = fill(&r, &text("Email"), false).await.expect("typed");
        assert_eq!(read.read_outcome(), ReadOutcome::Matched);
        let requests = asked(&r);
        let tap = requests
            .iter()
            .position(|(p, _)| p == "/tap-at-norm-coord")
            .unwrap();
        assert_eq!(count(&requests[..tap], "/tree"), 1, "{requests:?}");
        assert_eq!(count(&requests[tap..], "/tree"), 1, "{requests:?}");
        assert_eq!(requests[tap].1["ny"], (600.0 + 22.0) / 800.0);
        for route in ["/clear-text", "/input-text"] {
            let body = &requests.iter().find(|(p, _)| p == route).unwrap().1;
            assert_eq!(body["focusRect"][1], y / 800.0, "{route} {body}");
            let tapped = body.get("tapped").and_then(|t| t["identifier"].as_str());
            assert_eq!(tapped, name, "{route} {body}");
        }
    }
}

#[tokio::test]
async fn a_place_kept_from_the_tap_is_a_target_like_any_other() {
    let mut unjudged = matched();
    unjudged.as_object_mut().unwrap().remove("focusJudged");
    let r = stand_in(
        &screen(vec![nameless(600.0)]),
        &field(None),
        &[
            ("/tree", ok(json!(screen(vec![])))),
            ("/clear-text", ok(cleared())),
            ("/input-text", ok(unjudged)),
        ],
    );
    let read = fill(&r, &text("Email"), false).await.expect("typed");
    assert_eq!(read.unread_because(), Some("focus_not_judged"));
    assert_eq!(sent(&r), (1, 1));
}

#[tokio::test]
async fn a_refusal_says_whether_any_focus_was_seen_and_whether_the_target_was() {
    let field = field(None);
    let view = screen(vec![field.clone()]);
    let nothing = "no element held the keyboard focus for 6.0 s";
    let not_seen =
        json!({"ok": false, "error": "focus_not_seen", "waitedMs": 6000, "saw": nothing});
    let mut gone = refused(true);
    gone["tappedSeen"] = false.into();
    for clear in [false, true] {
        let done = if clear { "cleared" } else { "typed" };
        for (body, seen, focused) in [(&not_seen, true, None), (&gone, false, Some("other-field"))]
        {
            let p = route(Platform::Ios, clear);
            let r = stand_in(&view, &field, &[(p, ok(body.clone()))]);
            let d = driver(Platform::Ios, &r);
            let ask = TypedAsk::default();
            let e = if clear {
                d.clear(&id("email"), &ask, None, LOOK).await.map(drop)
            } else {
                d.fill_for(&id("email"), "abcdef", &ask, None, true, LOOK)
                    .await
                    .map(drop)
            }
            .expect_err("refused before any key");
            assert_eq!(e.code, FailureCode::ElementNotFound);
            assert_eq!(e.cause, Cause::Unknown);
            assert!(e.typed.is_none());
            let said = e.focus.expect("what the runner saw of the focus");
            assert_eq!((said.tapped_seen, said.waited_ms), (seen, Some(6000)));
            let name = said.focused.and_then(|f| f.identifier);
            assert_eq!(name.as_deref(), focused);
            if seen {
                assert_eq!(
                    e.message,
                    format!(
                        "{{ id=\"email\" }} was tapped and did not take keyboard focus, so nothing was {done}: {nothing}"
                    )
                );
            } else {
                assert!(
                    e.message
                        .contains("what was tapped is not in the runner's view of the screen"),
                    "{}",
                    e.message
                );
                assert!(e.message.ends_with(&format!("Nothing was {done}")));
            }
            assert_eq!(count(&asked(&r), p), 1);
        }
    }
}

#[tokio::test]
async fn key_events_for_one_call_names_no_ios_target_and_turning_the_mode_off_ends_it() {
    let field = field(None);
    let view = screen(vec![field.clone()]);
    for platform in BOTH {
        let typed = route(platform, false);
        let r = stand_in(&view, &field, &[(typed, ok(matched()))]);
        let mut d = driver(platform, &r);
        let forced = TypedAsk {
            key_events: true,
            ..TypedAsk::default()
        };
        d.fill_for(&id("email"), "abcdef", &forced, None, false, LOOK)
            .await
            .unwrap();
        d.set_force_key_events(true);
        d.set_force_key_events(false);
        d.fill_for(
            &id("email"),
            "abcdef",
            &TypedAsk::default(),
            None,
            false,
            LOOK,
        )
        .await
        .unwrap();
        let requests = asked(&r);
        let at: Vec<usize> = (0..requests.len())
            .filter(|i| requests[*i].0 == typed)
            .collect();
        assert_eq!(at.len(), 2, "{requests:?}");
        let modes = r.1.modes();
        assert_eq!(modes[at[0]].as_deref(), Some("key-events"), "{platform:?}");
        assert_eq!(modes[at[1]], None, "{platform:?}");
        let named = |i: usize| requests[i].1.get("tapped").is_some();
        assert_eq!(
            (named(at[0]), named(at[1])),
            (platform == Platform::Android, true),
            "{platform:?}"
        );
    }
}
