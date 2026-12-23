use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::looked::{FOCUS_AFTER_TAP, TYPED_READ_REST};
use smix_driver::{ClearRead, FocusJudged, IncludeScope, Platform, ReadOutcome, TypedAsk};
use smix_error::{Cause, FailureCode};
use smix_screen::{Rect, Role};
use smix_selector::describe_selector;

use crate::a_fill_whose_field_is_absent_types_nothing::{asked, count, node, text};
use crate::text_tap_fixture::*;

const TAP: &str = "/tap-at-norm-coord";
const LOOK: Duration = Duration::ZERO;

fn only_body<'a>(requests: &'a [(String, Value)], route: &str) -> &'a Value {
    assert_eq!(count(requests, route), 1, "{requests:?}");
    &requests.iter().find(|(p, _)| p == route).unwrap().1
}

/// `identity` is what names the target; every request carries where the tap
/// went beside it, and an Android one the element's box as well.
fn has_tap_identity(platform: Platform, body: &Value, identity: Value) {
    let mut tapped = body["tapped"].clone();
    let point = tapped.as_object_mut().and_then(|t| t.remove("point"));
    assert_eq!(tapped, identity, "{body:?}");
    assert_eq!(
        body.get("focusRect").is_some(),
        platform == Platform::Android,
        "{body:?}"
    );
    let place: Vec<f64> = serde_json::from_value(point.expect("a point")).expect("two numbers");
    assert_eq!(place.len(), 2, "{body:?}");
    assert!(place.iter().all(|n| *n > 0.0 && *n < 1.0), "{body:?}");
    assert_eq!(
        body["focusBoundMs"],
        FOCUS_AFTER_TAP.as_millis() as u64,
        "{body:?}"
    );
}

fn no_tap_identity(body: &Value) {
    let body = body.as_object().expect("a request body");
    assert!(!body.contains_key("tapped"), "{body:?}");
    assert!(!body.contains_key("focusBoundMs"), "{body:?}");
}

#[tokio::test]
async fn fill_names_the_wrapper_from_its_tap_and_waits_for_one_reply() {
    let bounds = Rect {
        x: 20.0,
        y: 200.0,
        w: 360.0,
        h: 300.0,
    };
    let mut wrapper = node(Some("wrapper"), "group", bounds, vec![field(None)]);
    wrapper.identifier = Some("details".into());
    let view = screen(vec![wrapper.clone()]);
    // the chain's label is not a source of names for the input request
    wrapper.label = Some("observed alias".into());
    for platform in BOTH {
        for delay in [Duration::ZERO, 2 * TYPED_READ_REST] {
            let typing = route(platform, false);
            let r = stand_in(
                &view,
                &wrapper,
                &[
                    (typing, ok(matched()).held_for(delay)),
                    ("/clear-text", ok(cleared())),
                ],
            );
            let d = driver(platform, &r);
            let read = d
                .fill_for(
                    &id("details"),
                    "abcdef",
                    &TypedAsk::default(),
                    None,
                    true,
                    LOOK,
                )
                .await
                .expect("the runner read the expected value");
            assert_eq!(read.read_outcome(), ReadOutcome::Matched);
            assert_eq!(read.focus_judged(), Some(FocusJudged::In));
            assert_eq!(read.warning(), None);
            let requests = asked(&r);
            only_body(&requests, TAP);
            let tap = requests.iter().position(|(p, _)| p == TAP).unwrap();
            assert!(count(&requests[..tap], "/tree") >= 1, "{requests:?}");
            assert_eq!(count(&requests[tap + 1..], "/tree"), 0, "{requests:?}");
            let identity = json!({"identifier": "details", "label": "wrapper"});
            let typed = only_body(&requests, typing);
            has_tap_identity(platform, typed, identity.clone());
            if platform == Platform::Android {
                let clear = only_body(&requests, "/clear-text");
                has_tap_identity(platform, clear, identity);
                let rect = json!([
                    bounds.x / 400.0,
                    bounds.y / 800.0,
                    bounds.w / 400.0,
                    bounds.h / 800.0
                ]);
                assert_eq!(typed["focusRect"], rect);
                assert_eq!(clear["focusRect"], rect);
                assert_eq!(requests[tap].1["ny"], (400.0 + 44.0 / 2.0) / 800.0);
                assert!(
                    requests
                        .iter()
                        .position(|(p, _)| p == "/clear-text")
                        .unwrap()
                        < requests.iter().position(|(p, _)| p == typing).unwrap()
                );
            } else {
                assert_eq!(count(&requests, "/clear-text"), 0, "{requests:?}");
                assert_eq!(typed["selector"], json!({"focused": true}));
            }
        }
    }
}

#[tokio::test]
async fn a_focus_refusal_stops_a_fill_or_clear_and_reads_the_screen_once() {
    let selector = text("Email");
    for platform in BOTH {
        let heading = heading(platform);
        let mut other = field(Some(OTHER_VALUE));
        other.label = Some("Other".into());
        other.identifier = Some("other-field".into());
        let view = screen(vec![heading.clone(), other]);
        for clear in [false, true] {
            let verb = if clear { "clear" } else { "fill" };
            let first = route(platform, clear || platform == Platform::Android);
            for takes_text in [false, true] {
                let r = stand_in(&view, &heading, &[(first, ok(refused(takes_text)))]);
                let d = driver(platform, &r);
                let include = Some(IncludeScope::AllWindows);
                let e = if clear {
                    d.clear(&selector, &smix_driver::TypedAsk::default(), include, LOOK)
                        .await
                        .expect_err("outside the target")
                } else {
                    d.fill_for(
                        &selector,
                        "abcdef",
                        &TypedAsk::default(),
                        include,
                        true,
                        LOOK,
                    )
                    .await
                    .expect_err("outside the target")
                };
                let requests = asked(&r);
                let identity = match platform {
                    Platform::Ios => json!({"label": "Email"}),
                    Platform::Android => json!({"text": "Email"}),
                };
                has_tap_identity(platform, only_body(&requests, first), identity);
                let refused_at = requests.iter().position(|(p, _)| p == first).unwrap();
                let after = &requests[refused_at + 1..];
                assert_eq!(count(after, "/tree"), 1, "{requests:?}");
                assert!(
                    after.iter().all(|(p, _)| !matches!(
                        p.as_str(),
                        "/fill" | "/clear" | "/clear-text" | "/input-text"
                    )),
                    "{requests:?}"
                );
                let trees: Vec<_> =
                    r.1.targets()
                        .into_iter()
                        .filter(|path| path.starts_with("GET /tree?"))
                        .collect();
                assert!(
                    trees.len() >= 2
                        && trees
                            .iter()
                            .all(|path| path.contains("include=all-windows")),
                    "{trees:?}"
                );
                assert_eq!(e.code, FailureCode::ElementNotFound);
                assert_eq!(e.selector.as_ref(), Some(&selector));
                assert!(e.typed.is_none());
                assert!(!e.visible_elements.is_empty());
                let said = describe_selector(&selector);
                let saw = r#"the keyboard focus is in other-type "other-field" at (10, 20, 100, 50) after 6.0 s"#;
                let done = if clear { "cleared" } else { "typed" };
                let want = if takes_text {
                    assert_eq!(e.cause, Cause::Unknown);
                    assert_eq!(
                        e.hint
                            .as_deref()
                            .unwrap()
                            .matches("use `with_force_key_events(true)`: ")
                            .count(),
                        usize::from(platform == Platform::Ios)
                    );
                    format!(
                        "{said} was tapped and did not take keyboard focus, so nothing was {done}: {saw}"
                    )
                } else {
                    assert_eq!(e.cause, FailureCode::ElementNotFound.usual_cause());
                    assert_eq!(
                        e.hint.as_deref(),
                        Some(
                            "name the field itself (role: textField with the same words, or its id)"
                        )
                    );
                    format!(
                        "{verb}: tapping {said} did not put the keyboard focus inside what it matched: {saw}. Nothing was {done}"
                    )
                };
                assert_eq!(e.message, want);
                for said in [e.message.as_str(), e.hint.as_deref().unwrap()] {
                    assert_eq!(said.matches(OTHER_VALUE).count(), 0, "{said}");
                }
            }
            let r = stand_in(
                &view,
                &heading,
                &[
                    (route(platform, false), ok(matched())),
                    (route(platform, true), ok(cleared())),
                ],
            );
            let d = driver(platform, &r);
            if clear {
                let read = d
                    .clear(&selector, &smix_driver::TypedAsk::default(), None, LOOK)
                    .await
                    .expect("clear");
                assert_eq!(read.before.unwrap().chars, 7);
                assert_eq!(read.after, ClearRead::Matched);
                assert_eq!(read.focus_judged, Some(FocusJudged::In));
            } else {
                let read = d
                    .fill_for(&selector, "abcdef", &TypedAsk::default(), None, true, LOOK)
                    .await
                    .expect("fill");
                assert_eq!(read.read_outcome(), ReadOutcome::Matched);
            }
            let requests = asked(&r);
            only_body(&requests, first);
            assert_eq!(
                count(&requests, route(platform, false)),
                usize::from(!clear)
            );
        }
    }
}

#[tokio::test]
async fn android_set_keeps_the_identity_on_clear_and_on_an_input_refusal() {
    let platform = Platform::Android;
    let field = field(None);
    let view = screen(vec![field.clone()]);
    for refuse in [true, false] {
        let answer = if refuse { refused(false) } else { matched() };
        let r = stand_in(
            &view,
            &field,
            &[("/clear-text", ok(cleared())), ("/input-text", ok(answer))],
        );
        let read = driver(platform, &r)
            .set_text(
                &id("email"),
                "abcdef",
                &TypedAsk::default(),
                None,
                true,
                LOOK,
            )
            .await;
        let requests = asked(&r);
        let clear = only_body(&requests, "/clear-text");
        let typed = only_body(&requests, "/input-text");
        assert_eq!(typed["method"], "setText");
        for body in [clear, typed] {
            has_tap_identity(
                platform,
                body,
                json!({"identifier": "email", "label": "Email"}),
            );
        }
        let write = requests
            .iter()
            .position(|(p, _)| p == "/input-text")
            .unwrap();
        if refuse {
            let e = read.expect_err("setText refused");
            assert_eq!(e.code, FailureCode::ElementNotFound);
            assert_eq!(e.cause, FailureCode::ElementNotFound.usual_cause());
            assert_eq!(
                e.message,
                r#"set_text: tapping { id="email" } did not put the keyboard focus inside what it matched: the keyboard focus is in other-type "other-field" at (10, 20, 100, 50) after 6.0 s. Nothing was typed. The field was emptied first: it held 7 characters"#
            );
            let typed = e.typed.expect("what the clear did");
            assert_eq!(typed.read_outcome(), ReadOutcome::Unread);
            assert_eq!(
                (typed.before().unwrap().chars, typed.clears()),
                (7, Some(1))
            );
            let after = &requests[write + 1..];
            assert_eq!(count(after, "/tree"), 1, "{requests:?}");
            assert_eq!(
                count(after, "/clear-text") + count(after, "/input-text"),
                0,
                "{requests:?}"
            );
        } else {
            assert_eq!(read.unwrap().before().unwrap().chars, 7);
            assert_eq!(requests.len(), write + 1);
        }
    }
}

#[tokio::test]
async fn focused_names_no_target_and_key_events_name_one_on_both_platforms() {
    let field = field(None);
    let view = screen(vec![field.clone()]);
    for platform in BOTH {
        for uses_key_events in [false, true] {
            let r = stand_in(
                &view,
                &field,
                &[
                    (route(platform, false), ok(matched())),
                    (route(platform, true), ok(cleared())),
                ],
            );
            let mut d = driver(platform, &r);
            d.set_force_key_events(uses_key_events);
            let selector = if uses_key_events {
                id("email")
            } else {
                focused()
            };
            let clear = d
                .clear(&selector, &smix_driver::TypedAsk::default(), None, LOOK)
                .await
                .unwrap();
            let fill = d
                .fill_for(&selector, "abcdef", &TypedAsk::default(), None, false, LOOK)
                .await
                .unwrap();
            let names_it = uses_key_events;
            let judged = names_it.then_some(FocusJudged::In);
            assert_eq!(clear.focus_judged, judged);
            assert_eq!(fill.focus_judged(), judged);
            assert_eq!(fill.focus_not_judged(), None);
            assert_eq!(fill.read_outcome(), ReadOutcome::Matched);
            let requests = asked(&r);
            assert_eq!(count(&requests, TAP), if uses_key_events { 2 } else { 0 });
            for clear in [false, true] {
                let body = only_body(&requests, route(platform, clear));
                if names_it {
                    has_tap_identity(
                        platform,
                        body,
                        json!({"identifier": "email", "label": "Email"}),
                    );
                } else {
                    no_tap_identity(body);
                }
            }
        }
    }
}

#[tokio::test]
async fn android_does_not_send_a_fields_text_as_its_tap_identity() {
    const WORDS: &str = "marker-which-may-be-a-field-value";
    let cases = [
        (Role::TextField, None, None, false),
        (Role::SecureTextField, Some(WORDS), None, false),
        (Role::StaticText, None, Some("City"), false),
        (Role::StaticText, Some(WORDS), None, false),
        (Role::StaticText, None, None, true),
    ];
    for (role, value, placeholder, names_by_text) in cases {
        let mut field = field(value);
        field.role = Some(role);
        field.raw_type = match role {
            Role::StaticText => "android.widget.AutoCompleteTextView",
            Role::SecureTextField => "secureTextField",
            _ => "textField",
        }
        .into();
        field.placeholder_value = placeholder.map(String::from);
        field.text = Some(WORDS.into());
        let view = screen(vec![field.clone()]);
        for secret in [false, true] {
            let r = stand_in(
                &view,
                &field,
                &[
                    ("/input-text", ok(matched())),
                    ("/clear-text", ok(cleared())),
                ],
            );
            let read = driver(Platform::Android, &r)
                .fill_for(
                    &id("email"),
                    "abcdef",
                    &TypedAsk {
                        secret,
                        ..TypedAsk::default()
                    },
                    None,
                    true,
                    LOOK,
                )
                .await
                .expect("matched");
            assert_eq!(read.read_outcome(), ReadOutcome::Matched);
            let requests = asked(&r);
            for route in ["/clear-text", "/input-text"] {
                let body = only_body(&requests, route);
                assert_eq!(
                    body.to_string().matches(WORDS).count(),
                    usize::from(names_by_text)
                );
                let mut identity = json!({"identifier": "email", "label": "Email"});
                if names_by_text {
                    identity["text"] = WORDS.into();
                }
                has_tap_identity(Platform::Android, body, identity);
            }
        }
    }
}

#[tokio::test]
async fn an_android_target_gone_at_the_end_of_settling_is_never_tapped() {
    let field = field(None);
    let view = screen(vec![field.clone()]);
    let r = stand_in(
        &view,
        &field,
        &[
            ("/tree", ok(json!(screen(vec![])))),
            ("/clear-text", ok(cleared())),
            ("/input-text", ok(matched())),
        ],
    );
    let settle = smix_driver::settle::Settle::new(Duration::ZERO, 2);
    let error = driver_with_settle(Platform::Android, &r, settle)
        .fill_for(
            &id("email"),
            "abcdef",
            &TypedAsk::default(),
            None,
            true,
            LOOK,
        )
        .await
        .expect_err("the target went away instead of settling");
    let requests = asked(&r);
    assert_eq!(error.code, FailureCode::ElementNotFound);
    assert_eq!(error.selector, Some(id("email")));
    assert!(
        error.message.contains("was on screen and then gone"),
        "{}",
        error.message
    );
    assert_eq!(count(&requests, "/tree"), 2, "{requests:?}");
    for route in [TAP, "/clear-text", "/input-text"] {
        assert_eq!(count(&requests, route), 0, "{requests:?}");
    }
}
