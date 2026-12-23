//! A frame drawn around its input can have the name of another row's input.
//! That name would find the other row, so the request says only where the
//! tap went, and the focused field is the one asked for when it holds that
//! place.

use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{FocusJudged, Platform, TypedAsk, TypedRead};
use smix_error::{Cause, FailureCode};
use smix_screen::{A11yNode, Role};
use smix_selector::{Modifiers, Selector, describe_selector};
use smix_selector_resolver::failure::ExpectationFailure;

use crate::a_fill_whose_field_is_absent_types_nothing::{Runner, asked, count};
use crate::a_shared_name_is_looked_for_again::{after_the_tap, body, fill, label, point};
use crate::plain_runner::Answer;
use crate::shared_name_runner::{Scene, element, input, runner_of};
use crate::text_tap_fixture::{BOTH, driver, id, route, screen, stand_in};

const WAS: &str = "did not put the keyboard focus where it was tapped: the keyboard focus is in \
                   textField \"\" at (1, 2, 3, 4) after 6.0 s. smix does not read what matched as \
                   a field, and another element carries its name too.";
const A_FIELD_HAS_IT: &str = "a field carries the same name: to fill that one, name it as a field \
                              (its id, or role: textField with the same words); to fill another, \
                              give it an identifier of its own and name that";
const NO_FIELD_HAS_IT: &str = "name the field itself: give it an identifier of its own";

/// A frame at `y`, its input drawn inside it, and a second input with the
/// frame's identifier.
fn rows(y: f64) -> Vec<A11yNode> {
    vec![
        element("group", "a", "Pears", [40.0, y, 300.0, 40.0], vec![]),
        input("one", "", "", [60.0, y + 5.0, 260.0, 30.0]),
        input("two", "a", "Apples", [40.0, y + 60.0, 300.0, 40.0]),
    ]
}

/// [`rows`] with the frame's input beside the place a tap of the frame goes.
fn rows_with_the_input_at_the_side(y: f64) -> Vec<A11yNode> {
    let mut rows = rows(y);
    rows[1] = input("one", "", "", [260.0, y + 5.0, 70.0, 30.0]);
    rows
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verb {
    Fill,
    Clear,
    SetText,
}

impl Verb {
    fn all(platform: Platform) -> &'static [Verb] {
        match platform {
            Platform::Ios => &[Verb::Fill, Verb::Clear],
            Platform::Android => &[Verb::Fill, Verb::Clear, Verb::SetText],
        }
    }

    async fn on(
        self,
        platform: Platform,
        r: &Runner,
        selector: &Selector,
    ) -> Result<Option<TypedRead>, ExpectationFailure> {
        let ask = TypedAsk::default();
        let d = driver(platform, r);
        let once = Duration::ZERO;
        match self {
            Verb::Fill => fill(platform, r, selector).await.map(Some),
            Verb::Clear => d.clear(selector, &ask, None, once).await.map(|_| None),
            Verb::SetText => d
                .set_text(selector, "abcdef", &ask, None, true, once)
                .await
                .map(Some),
        }
    }

    fn said(self) -> (&'static str, &'static str) {
        match self {
            Verb::Fill => ("fill", "typed"),
            Verb::Clear => ("clear", "cleared"),
            Verb::SetText => ("set_text", "typed"),
        }
    }
}

/// The first request after the tap says the place and nothing else.
fn says_only_the_place(platform: Platform, sent: &Value, [x, y]: [f64; 2]) {
    match platform {
        Platform::Ios => assert_eq!(sent["tapped"], json!({"point": point(x, y)})),
        Platform::Android => {
            assert!(sent.get("tapped").is_none(), "{sent}");
            assert_eq!(sent["focusRect"], json!([x / 400.0, y / 800.0, 0.0, 0.0]));
        }
    }
}

#[tokio::test]
async fn a_frame_whose_input_took_no_focus_leaves_the_other_row() {
    let mut overlapping = rows(300.0);
    overlapping[2] = input("two", "a", "Apples", [40.0, 330.0, 300.0, 40.0]);
    let screens = [
        ("the other row apart", rows(300.0)),
        ("the other row over the frame's box", overlapping),
        (
            "no input under the place of the tap",
            rows_with_the_input_at_the_side(300.0),
        ),
    ];
    for platform in BOTH {
        for verb in Verb::all(platform) {
            for (what, shows) in &screens {
                let mut scene = Scene::still(platform, shows.clone(), "two");
                scene.values = vec![("two", "7")];
                let (r, values) = runner_of(scene);
                let e = verb
                    .on(platform, &r, &label("Pears"))
                    .await
                    .expect_err(&format!("{platform:?} {verb:?}: {what}"));
                assert!(e.focus.is_some(), "{}", e.message);
                assert_eq!(values.lock().unwrap()["two"], "7", "{what}");
                let after = after_the_tap(&r);
                let first = route(
                    platform,
                    *verb == Verb::Clear || platform == Platform::Android,
                );
                says_only_the_place(platform, body(&after, first), [190.0, 320.0]);
                assert_eq!(count(&after, "/input-text"), 0, "{after:?}");
            }
        }
    }
}

#[tokio::test]
async fn the_refusal_tells_to_name_the_field() {
    let captioned = |identifier| {
        vec![
            element(
                "group",
                identifier,
                "Pears",
                [40.0, 300.0, 300.0, 40.0],
                vec![],
            ),
            input("one", "", "", [60.0, 305.0, 260.0, 30.0]),
            element(
                "staticText",
                identifier,
                "Pears",
                [40.0, 260.0, 300.0, 30.0],
                vec![],
            ),
            input("two", "b", "Apples", [40.0, 400.0, 300.0, 40.0]),
        ]
    };
    let wrapped = vec![
        element("group", "a", "Pears", [40.0, 300.0, 300.0, 40.0], vec![]),
        input("one", "", "", [60.0, 305.0, 260.0, 30.0]),
        element(
            "group",
            "a",
            "Apples",
            [40.0, 400.0, 300.0, 40.0],
            vec![input("two", "", "", [60.0, 405.0, 260.0, 30.0])],
        ),
    ];
    // android says the first takes text and the second does not
    let side = rows_with_the_input_at_the_side(300.0);
    let screens = [
        ("another field has the name", rows(300.0), A_FIELD_HAS_IT),
        ("and the tap was in no field", side, A_FIELD_HAS_IT),
        ("a caption has the name", captioned("a"), NO_FIELD_HAS_IT),
        ("a caption has the label", captioned(""), NO_FIELD_HAS_IT),
        (
            "a wrapper of another field has it",
            wrapped,
            NO_FIELD_HAS_IT,
        ),
    ];
    let selector = label("Pears");
    for platform in BOTH {
        for verb in Verb::all(platform) {
            for (what, shows, hint) in &screens {
                let (r, values) = runner_of(Scene::still(platform, shows.clone(), "two"));
                let e = verb
                    .on(platform, &r, &selector)
                    .await
                    .expect_err(&format!("{platform:?} {verb:?}: {what}"));
                let (name, done) = verb.said();
                assert_eq!(
                    e.message,
                    format!(
                        "{name}: tapping {} {WAS} Nothing was {done}",
                        describe_selector(&selector)
                    ),
                    "{what}"
                );
                assert_eq!(e.hint.as_deref(), Some(*hint), "{what}");
                assert_eq!(
                    (e.code, e.cause),
                    (FailureCode::ElementNotFound, Cause::Flow)
                );
                assert!(values.lock().unwrap().is_empty(), "{what}");
            }
        }
    }
}

#[tokio::test]
async fn the_frames_own_input_is_filled_where_it_is_now() {
    // gone from the second reading, and nothing moved
    let mut renamed = rows(300.0);
    renamed[0] = element("group", "a", "Plums", [40.0, 300.0, 300.0, 40.0], vec![]);
    let screens = [
        ("nothing moved", rows(300.0), rows(300.0), 320.0),
        ("the keyboard moved both", rows(600.0), rows(300.0), 320.0),
        ("not found again", rows(300.0), renamed, 320.0),
    ];
    for platform in BOTH {
        for (what, before, after_tap, y) in &screens {
            for says_cleared_rect in [true, false] {
                let mut scene =
                    Scene::still(platform, before.clone(), "one").after_the_tap(after_tap.clone());
                scene.says_cleared_rect = says_cleared_rect;
                let (r, values) = runner_of(scene);
                let read = fill(platform, &r, &label("Pears"))
                    .await
                    .unwrap_or_else(|e| panic!("{platform:?} {what}: {}", e.message));
                assert_eq!(read.focus_judged(), Some(FocusJudged::InBox), "{what}");
                {
                    let values = values.lock().unwrap();
                    assert_eq!(values["one"], "abcdef", "{what}");
                    assert_eq!(values.get("two"), None, "{what}");
                }
                let after = after_the_tap(&r);
                if platform == Platform::Ios {
                    says_only_the_place(platform, body(&after, "/fill"), [190.0, *y]);
                    continue;
                }
                says_only_the_place(platform, body(&after, "/clear-text"), [190.0, *y]);
                let typed = body(&after, "/input-text");
                if says_cleared_rect {
                    // the box of the very field that was cleared
                    assert!(typed.get("tapped").is_none(), "{typed}");
                    assert_eq!(
                        typed["focusRect"],
                        json!([0.15, 305.0 / 800.0, 0.65, 30.0 / 800.0])
                    );
                } else {
                    says_only_the_place(platform, typed, [190.0, *y]);
                }
            }
        }
    }
}

/// The frame has no name until the second reading, which finds it with the
/// name of the other row's input.
#[tokio::test]
async fn a_name_first_seen_after_the_tap_is_not_sent_when_it_is_anothers() {
    let shows = |identifier: &str| {
        let mut rows = rows(300.0);
        let at = [40.0, 300.0, 300.0, 40.0];
        rows[0] = element("cell", identifier, "", at, vec![]);
        rows[0].role = Some(Role::Cell);
        rows
    };
    let selector = Selector::Role {
        role: Role::Cell,
        name: None,
        modifiers: Modifiers::default(),
    };
    for platform in BOTH {
        for (focus, says_cleared_rect) in [("one", true), ("one", false), ("two", true)] {
            let mut scene = Scene::still(platform, shows(""), focus).after_the_tap(shows("a"));
            scene.says_cleared_rect = says_cleared_rect;
            let (r, values) = runner_of(scene);
            let filled = fill(platform, &r, &selector).await;
            let values = values.lock().unwrap();
            let after = after_the_tap(&r);
            let first = route(platform, platform == Platform::Android);
            says_only_the_place(platform, body(&after, first), [190.0, 320.0]);
            assert_eq!(values.get("two"), None, "{platform:?} {focus}");
            if focus == "one" {
                let read = filled.unwrap_or_else(|e| panic!("{platform:?}: {}", e.message));
                assert_eq!(read.focus_judged(), Some(FocusJudged::InBox));
                assert_eq!(values["one"], "abcdef");
                if platform == Platform::Android {
                    let typed = body(&after, "/input-text");
                    if says_cleared_rect {
                        // the box of the very field that was cleared
                        assert!(typed.get("tapped").is_none(), "{typed}");
                        assert_eq!(
                            typed["focusRect"],
                            json!([0.15, 305.0 / 800.0, 0.65, 30.0 / 800.0])
                        );
                    } else {
                        says_only_the_place(platform, typed, [190.0, 320.0]);
                    }
                }
            } else {
                let e = filled.expect_err("the focus is in the other row");
                assert!(e.message.contains(WAS), "{}", e.message);
                assert_eq!(e.hint.as_deref(), Some(A_FIELD_HAS_IT));
                assert_eq!(values.get("one"), None);
            }
        }
    }
}

#[tokio::test]
async fn a_place_on_the_fields_edge_is_in_it_on_ios_and_not_on_android() {
    let shows = || {
        let mut rows = rows(300.0);
        rows[1] = input("one", "", "", [60.0, 320.0, 260.0, 20.0]);
        rows
    };
    for platform in BOTH {
        let (r, values) = runner_of(Scene::still(platform, shows(), "one"));
        let filled = fill(platform, &r, &label("Pears")).await;
        assert_eq!(filled.is_ok(), platform == Platform::Ios, "{platform:?}");
        let values = values.lock().unwrap();
        assert_eq!(values.contains_key("one"), filled.is_ok());
    }
}

#[tokio::test]
async fn android_says_what_the_clear_did_when_the_field_then_left_the_place() {
    let platform = Platform::Android;
    let mut scene = Scene::still(platform, rows(500.0), "one");
    scene.shows[2] = rows(400.0);
    scene.values = vec![("one", "7")];
    scene.says_cleared_rect = false;
    let (r, values) = runner_of(scene);
    let e = fill(platform, &r, &label("Pears"))
        .await
        .expect_err("the field is no longer at the place of the tap");
    assert!(e.message.contains(WAS), "{}", e.message);
    assert!(
        e.message
            .ends_with("Nothing was typed. The field was emptied first: it held 1 characters"),
        "{}",
        e.message
    );
    assert_eq!(values.lock().unwrap()["one"], "");
    assert_eq!(count(&after_the_tap(&r), "/input-text"), 1);
}

#[tokio::test]
async fn a_field_beside_a_caption_of_its_name_still_sends_the_name() {
    let at = [40.0, 300.0, 300.0, 40.0];
    let shows = vec![
        element("staticText", "a", "", [40.0, 260.0, 300.0, 30.0], vec![]),
        input("one", "a", "", at),
    ];
    for platform in BOTH {
        let (r, values) = runner_of(Scene::still(platform, shows.clone(), "one"));
        let read = fill(platform, &r, &id("a")).await.expect("filled");
        assert_eq!(read.focus_judged(), Some(FocusJudged::In));
        assert_eq!(values.lock().unwrap()["one"], "abcdef");
        let after = after_the_tap(&r);
        assert_eq!(count(&after, "/tree"), 0, "{after:?}");
        let sent = body(&after, route(platform, false));
        assert_eq!(sent["tapped"]["identifier"], "a");
    }
}

#[tokio::test]
async fn an_older_runner_that_refuses_a_place_is_told_of_the_name_not_sent() {
    let shows = rows(300.0);
    let refusal = Answer::new(
        "400 Bad Request",
        json!({"ok": false, "error": "bad_request",
            "reason": "tapped names no identifier and no label"})
        .to_string(),
    );
    for verb in Verb::all(Platform::Ios) {
        let sent_to = route(Platform::Ios, *verb == Verb::Clear);
        let r = stand_in(
            &screen(shows.clone()),
            &shows[0],
            &[(sent_to, refusal.clone())],
        );
        let selector = label("Pears");
        let e = verb
            .on(Platform::Ios, &r, &selector)
            .await
            .expect_err("the runner took no place");
        let (name, done) = verb.said();
        assert_eq!(
            e.message,
            format!(
                "{name}: the runner is older than this smix and cannot judge a field with no \
                 name, so nothing was {done}: smix did not send the name of {}, because another \
                 element carries it too",
                describe_selector(&selector)
            )
        );
        assert_eq!(count(&asked(&r), sent_to), 1);
    }
}
