//! A name that two elements carry does not say which of them was tapped, so
//! the runner goes by place, and the place the tap was aimed at is from
//! before the keyboard moved the screen. The field is looked for once more.

use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{ClearRead, FocusJudged, Platform, ReadOutcome, TypedAsk, TypedRead};
use smix_error::{Cause, FailureCode};
use smix_screen::A11yNode;
use smix_selector::{Modifiers, Selector};
use smix_selector_resolver::failure::ExpectationFailure;

use crate::a_fill_whose_field_is_absent_types_nothing::{Runner, asked, count, text};
use crate::shared_name_runner::{Scene, element, input, runner_of, window};
use crate::text_tap_fixture::{BOTH, driver, id, route};

const TAP: &str = "/tap-at-norm-coord";

pub(crate) fn label(l: &str) -> Selector {
    Selector::Label {
        label: l.into(),
        modifiers: Modifiers::default(),
    }
}

pub(crate) async fn fill(
    platform: Platform,
    r: &Runner,
    selector: &Selector,
) -> Result<TypedRead, ExpectationFailure> {
    driver(platform, r)
        .fill_for(
            selector,
            "abcdef",
            &TypedAsk::default(),
            None,
            true,
            Duration::ZERO,
        )
        .await
}

pub(crate) fn after_the_tap(r: &Runner) -> Vec<(String, Value)> {
    let all = asked(r);
    let tap = all.iter().position(|(p, _)| p == TAP).expect("a tap");
    all[tap + 1..].to_vec()
}

pub(crate) fn body<'a>(requests: &'a [(String, Value)], route: &str) -> &'a Value {
    assert_eq!(count(requests, route), 1, "{requests:?}");
    &requests.iter().find(|(p, _)| p == route).unwrap().1
}

pub(crate) fn point(x: f64, y: f64) -> Value {
    json!([x / 400.0, y / 800.0])
}

/// Two rows with one identifier, the first at `y`.
fn twins(y: f64) -> Vec<A11yNode> {
    vec![
        input("one", "quantity", "Apples", [40.0, y, 300.0, 40.0]),
        input("two", "quantity", "Pears", [40.0, y + 60.0, 300.0, 40.0]),
    ]
}

#[tokio::test]
async fn a_row_the_keyboard_moved_is_filled_by_where_it_is_now() {
    for platform in BOTH {
        let scene = Scene::still(platform, twins(600.0), "two").after_the_tap(twins(300.0));
        let (r, values) = runner_of(scene);
        let read = fill(platform, &r, &label("Pears"))
            .await
            .unwrap_or_else(|e| panic!("{platform:?}: {}", e.message));
        assert_eq!(read.read_outcome(), ReadOutcome::Matched);
        assert_eq!(read.focus_judged(), Some(FocusJudged::InBox));
        let values = values.lock().unwrap();
        assert_eq!(values.get("two").map(String::as_str), Some("abcdef"));
        assert_eq!(values.get("one"), None);
        let after = after_the_tap(&r);
        assert_eq!(count(&after, "/tree"), 1, "{after:?}");
        let sent = body(&after, route(platform, false));
        let mut tapped =
            json!({"identifier": "quantity", "label": "Pears", "point": point(190.0, 380.0)});
        // the Android runner is told the name is shared; the iOS one is not
        if platform == Platform::Android {
            tapped["shared"] = json!(true);
        }
        assert_eq!(sent["tapped"], tapped);
        if platform == Platform::Android {
            assert_eq!(
                sent["focusRect"],
                json!([0.1, 360.0 / 800.0, 0.75, 40.0 / 800.0])
            );
            assert_eq!(body(&after, "/clear-text")["tapped"], sent["tapped"]);
        }
    }
}

#[tokio::test]
async fn only_a_name_that_could_be_anothers_is_looked_for_again() {
    let at = [40.0, 300.0, 300.0, 40.0];
    let low = [40.0, 500.0, 300.0, 40.0];
    let search = |children| {
        let mut n = element("searchField", "a", "", at, children);
        n.role = Some(smix_screen::Role::SearchField);
        n
    };
    let rows = [
        ("one field", vec![input("one", "a", "", at)], 0),
        (
            "a search field holding its one input",
            vec![search(vec![input("one", "a", "", at)])],
            0,
        ),
        (
            "a frame holding its one input",
            vec![element(
                "group",
                "a",
                "",
                at,
                vec![input("one", "", "", at)],
            )],
            0,
        ),
        (
            "an editable element over two inputs",
            vec![search(vec![
                input("one", "", "", at),
                input("two", "", "", low),
            ])],
            1,
        ),
        (
            "a frame, the input beside it and a caption with its name",
            vec![
                element("group", "a", "", at, vec![]),
                input("one", "", "", at),
                element("staticText", "a", "", low, vec![]),
            ],
            1,
        ),
    ];
    for platform in BOTH {
        for (what, shows, looks) in &rows {
            let (r, values) = runner_of(Scene::still(platform, shows.clone(), "one"));
            let read = fill(platform, &r, &id("a"))
                .await
                .unwrap_or_else(|e| panic!("{platform:?} {what}: {}", e.message));
            assert_eq!(read.read_outcome(), ReadOutcome::Matched, "{what}");
            assert_eq!(values.lock().unwrap()["one"], "abcdef", "{what}");
            let after = after_the_tap(&r);
            assert_eq!(count(&after, "/tree"), *looks, "{platform:?} {what}");
        }
    }
}

#[tokio::test]
async fn a_frame_beside_its_input_is_looked_for_again_when_another_input_has_its_identifier() {
    let rows = |y: f64| {
        vec![
            element("group", "a", "Pears", [40.0, y, 300.0, 40.0], vec![]),
            input("one", "", "", [60.0, y + 5.0, 260.0, 30.0]),
            input("two", "a", "Apples", [40.0, y + 60.0, 300.0, 40.0]),
        ]
    };
    for platform in BOTH {
        let scene = Scene::still(platform, rows(600.0), "one").after_the_tap(rows(300.0));
        let (r, values) = runner_of(scene);
        fill(platform, &r, &label("Pears"))
            .await
            .unwrap_or_else(|e| panic!("{platform:?}: {}", e.message));
        let values = values.lock().unwrap();
        assert_eq!(values["one"], "abcdef");
        assert_eq!(values.get("two"), None);
    }
}

#[tokio::test]
async fn the_place_sent_for_a_wrapper_is_the_field_it_holds() {
    let rows = |y: f64| {
        let row = |title, label, y| {
            let inner = input(title, "", "", [280.0, y, 80.0, 40.0]);
            element("cell", "row", label, [20.0, y, 360.0, 40.0], vec![inner])
        };
        vec![row("one", "Apples", y), row("two", "Pears", y + 60.0)]
    };
    for platform in BOTH {
        for (moved_to, y) in [(600.0, 680.0), (300.0, 380.0)] {
            let scene = Scene::still(platform, rows(600.0), "two").after_the_tap(rows(moved_to));
            let (r, values) = runner_of(scene);
            fill(platform, &r, &label("Pears"))
                .await
                .unwrap_or_else(|e| panic!("{platform:?}: {}", e.message));
            assert_eq!(values.lock().unwrap()["two"], "abcdef");
            let after = after_the_tap(&r);
            let mut tapped =
                json!({"identifier": "row", "label": "Pears", "point": point(320.0, y)});
            if platform == Platform::Android {
                tapped["shared"] = json!(true);
            }
            assert_eq!(
                body(&after, route(platform, false))["tapped"],
                tapped,
                "{platform:?}"
            );
        }
    }
}

#[tokio::test]
async fn a_field_not_found_again_is_sent_with_the_place_of_the_tap() {
    for platform in BOTH {
        let scene = Scene::still(platform, twins(300.0), "two").after_the_tap(vec![
            input("two", "quantity", "Oranges", [40.0, 360.0, 300.0, 40.0]),
            input("one", "quantity", "Apples", [40.0, 300.0, 300.0, 40.0]),
        ]);
        let (r, _) = runner_of(scene);
        fill(platform, &r, &label("Pears")).await.expect("in place");
        let after = after_the_tap(&r);
        assert_eq!(
            body(&after, route(platform, false))["tapped"]["point"],
            point(190.0, 380.0)
        );
    }
}

#[tokio::test]
async fn android_types_where_the_clear_left_the_field() {
    let platform = Platform::Android;
    // a help text above the rows folds away once the first is empty; a frame
    // from 480 to 520 still holds the point that was tapped, at its edge
    for (left_at, sent_at) in [(400.0, 420.0), (480.0, 520.0), (490.0, 520.0)] {
        for says_cleared_rect in [true, false] {
            let mut scene = Scene::still(platform, twins(500.0), "one");
            scene.shows[2] = twins(left_at);
            scene.values = vec![("one", "7")];
            scene.says_cleared_rect = says_cleared_rect;
            let (r, values) = runner_of(scene);
            let read = fill(platform, &r, &label("Apples")).await;
            let after = after_the_tap(&r);
            let cleared = body(&after, "/clear-text");
            let typed = body(&after, "/input-text");
            assert_eq!(count(&after, "/tree"), if read.is_ok() { 1 } else { 2 });
            assert_eq!(typed["tapped"]["identifier"], "quantity");
            if !says_cleared_rect {
                assert_eq!(typed["focusRect"], cleared["focusRect"]);
                assert_eq!(typed["tapped"], cleared["tapped"]);
                continue;
            }
            let read = read.unwrap_or_else(|e| panic!("{left_at}: {}", e.message));
            assert_eq!(read.read_outcome(), ReadOutcome::Matched);
            assert_eq!(values.lock().unwrap()["one"], "abcdef");
            assert_eq!(typed["tapped"]["point"], point(190.0, sent_at), "{left_at}");
            assert_eq!(
                typed["focusRect"],
                json!([0.1, left_at / 800.0, 0.75, 40.0 / 800.0])
            );
        }
    }
}

#[tokio::test]
async fn android_fills_the_first_of_two_rows_that_hold_the_same_text() {
    let platform = Platform::Android;
    let mut scene = Scene::still(platform, twins(300.0), "one");
    scene.values = vec![("one", "1"), ("two", "1")];
    let (r, values) = runner_of(scene);
    let read = fill(platform, &r, &text("1")).await.expect("filled");
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
    let values = values.lock().unwrap();
    assert_eq!((&*values["one"], &*values["two"]), ("abcdef", "1"));
}

#[tokio::test]
async fn android_types_nothing_into_a_field_floating_over_the_one_it_cleared() {
    let platform = Platform::Android;
    let editor = input("editor", "body", "Notes", [0.0, 100.0, 400.0, 600.0]);
    let float = [0.0, 350.0, 400.0, 100.0];
    let mut scene = Scene::still(
        platform,
        vec![
            window(1, [0.0, 0.0, 400.0, 800.0], vec![editor]),
            window(2, float, vec![input("find", "body", "Find", float)]),
        ],
        "editor",
    );
    scene.focus[1] = "find";
    scene.values = vec![("editor", "old")];
    let (r, values) = runner_of(scene);
    let e = fill(platform, &r, &label("Notes"))
        .await
        .expect_err("the focus went to the field that floats over it");
    let all = asked(&r);
    let tap = &all.iter().find(|(p, _)| p == TAP).unwrap().1;
    let tapped_y = tap["ny"].as_f64().unwrap() * 800.0;
    assert!(!(350.0..=450.0).contains(&tapped_y), "{tap:?}");
    for route in ["/clear-text", "/input-text"] {
        assert_eq!(
            body(&all, route)["tapped"]["point"],
            json!([tap["nx"], tap["ny"]]),
            "{route}"
        );
    }
    let values = values.lock().unwrap();
    assert_eq!((&*values["editor"], values.get("find")), ("", None));
    assert!(
        e.message
            .contains("and that name does not identify a single target. Nothing was typed"),
        "{}",
        e.message
    );
    assert!(e.message.ends_with("it held 3 characters"), "{}", e.message);
}

#[tokio::test]
async fn a_focus_in_the_other_twin_is_refused_as_a_name_that_is_not_one_targets() {
    for platform in BOTH {
        for clear in [false, true] {
            let (r, values) = runner_of(Scene::still(platform, twins(300.0), "one"));
            let e = if clear {
                driver(platform, &r)
                    .clear(&label("Pears"), &TypedAsk::default(), None, Duration::ZERO)
                    .await
                    .map(|c| assert_eq!(c.after, ClearRead::Matched))
                    .expect_err("the other row holds the focus")
            } else {
                fill(platform, &r, &label("Pears"))
                    .await
                    .expect_err("the other row holds the focus")
            };
            let (verb, done) = if clear {
                ("clear", "cleared")
            } else {
                ("fill", "typed")
            };
            assert_eq!(
                e.message,
                format!(
                    "{verb}: tapping {} did not put the keyboard focus in it: the keyboard focus \
                     is in textField \"\" at (1, 2, 3, 4) after 6.0 s, and that name does not \
                     identify a single target. Nothing was {done}",
                    smix_selector::describe_selector(&label("Pears"))
                )
            );
            assert_eq!(
                e.hint.as_deref(),
                Some("give each field its own identifier")
            );
            assert_eq!(
                (e.code, e.cause),
                (FailureCode::ElementNotFound, Cause::Flow)
            );
            assert!(values.lock().unwrap().is_empty());
            let after = after_the_tap(&r);
            let first = route(platform, clear || platform == Platform::Android);
            assert_eq!(count(&after, first), 1);
            assert_eq!(count(&after, "/input-text"), 0, "{after:?}");
        }
    }
}
