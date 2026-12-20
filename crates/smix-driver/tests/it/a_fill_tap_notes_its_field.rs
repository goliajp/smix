//! An Android fill's tap asks the runner to note the field under its point,
//! and the typing requests send back the number the runner answered: the
//! runner then knows that field again wherever the keyboard moved it.

use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{Entry, FocusJudged, PlaceTap, Platform, ReadOutcome, TypedAsk};
use smix_error::FailureCode;

use crate::a_fill_whose_field_is_absent_types_nothing::{asked, count, text};
use crate::a_shared_name_is_looked_for_again::{fill, label};
use crate::shared_name_runner::{Scene, element, input, runner_of, window};
use crate::text_tap_fixture::{driver, field, id, screen, stand_in};

const TAP: &str = "/tap-at-norm-coord";
const TYPING: [&str; 2] = ["/clear-text", "/input-text"];

fn bodies<'a>(requests: &'a [(String, Value)], route: &str) -> Vec<&'a Value> {
    requests
        .iter()
        .filter(|(p, _)| p == route)
        .map(|(_, b)| b)
        .collect()
}

/// A frame labelled `Pears` around its one input, beside another row.
fn wrapped() -> Vec<smix_screen::A11yNode> {
    vec![
        input("one", "", "Apples", [40.0, 300.0, 300.0, 40.0]),
        element(
            "group",
            "",
            "Pears",
            [40.0, 600.0, 320.0, 60.0],
            vec![input("two", "", "", [200.0, 610.0, 150.0, 40.0])],
        ),
    ]
}

#[tokio::test]
async fn the_tap_notes_the_field_a_wrapper_holds_and_both_requests_send_its_number() {
    let (r, values) = runner_of(Scene::still(Platform::Android, wrapped(), "two").noting());
    let read = fill(Platform::Android, &r, &label("Pears"))
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
    assert_eq!(values.lock().unwrap()["two"], "abcdef");
    let requests = asked(&r);
    let taps = bodies(&requests, TAP);
    assert_eq!(taps.len(), 1, "{requests:?}");
    // the box of the input, not of the frame
    assert_eq!(
        taps[0]["noteField"],
        json!([0.5, 610.0 / 800.0, 0.375, 0.05]),
        "{requests:?}"
    );
    let mut sent = 0;
    for route in TYPING {
        for body in bodies(&requests, route) {
            assert_eq!(body["fieldNote"], json!(1), "{route}: {body}");
            sent += 1;
        }
    }
    assert_eq!(sent, 2, "{requests:?}");
    // the name is the frame's alone: not said to be shared
    for route in TYPING {
        assert_eq!(
            bodies(&requests, route)[0]["tapped"].get("shared"),
            None,
            "{route}"
        );
    }
}

/// The box goes with the root of the window it was read in, so the runner
/// can compare the two relative to their roots; a tree with no window above
/// the field, or a field read through a probe that does not say its root's
/// window, sends no root.
#[tokio::test]
async fn the_tap_sends_the_root_of_the_window_the_field_is_in() {
    let field = input("two", "", "Pears", [40.0, 600.0, 320.0, 40.0]);
    let screen = element(
        "android.view.WindowRoot",
        "",
        "",
        [0.0, 0.0, 400.0, 800.0],
        vec![window(1, [0.0, 100.0, 400.0, 700.0], vec![field])],
    );
    let (r, _) = runner_of(Scene::still(Platform::Android, vec![screen], "two").noting());
    fill(Platform::Android, &r, &label("Pears"))
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    let requests = asked(&r);
    let taps = bodies(&requests, TAP);
    assert_eq!(
        taps[0]["noteField"],
        json!([0.1, 0.75, 0.8, 0.05]),
        "{requests:?}"
    );
    assert_eq!(
        taps[0]["noteRoot"],
        json!([0.0, 0.125, 1.0, 0.875]),
        "{requests:?}"
    );
    // a field read through a probe too old to say its root's window: no
    // root
    let field = input("two", "", "Pears", [40.0, 600.0, 320.0, 40.0]);
    let row = element(
        "ComposeView",
        "",
        "",
        [0.0, 500.0, 400.0, 200.0],
        vec![field],
    );
    let probe = element(
        "SemanticsRoots",
        "",
        "",
        [0.0, 0.0, 400.0, 800.0],
        vec![row],
    );
    let screen = element(
        "android.view.WindowRoot",
        "",
        "",
        [0.0, 0.0, 400.0, 800.0],
        vec![probe],
    );
    let (r, _) = runner_of(Scene::still(Platform::Android, vec![screen], "two").noting());
    fill(Platform::Android, &r, &label("Pears"))
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    let requests = asked(&r);
    let taps = bodies(&requests, TAP);
    assert_eq!(
        taps[0]["noteField"],
        json!([0.1, 0.75, 0.8, 0.05]),
        "{requests:?}"
    );
    assert_eq!(taps[0].get("noteRoot"), None, "{requests:?}");
    // no window above the field: no root
    let (r, _) = runner_of(Scene::still(Platform::Android, wrapped(), "two").noting());
    fill(Platform::Android, &r, &label("Pears"))
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    let requests = asked(&r);
    assert_eq!(
        bodies(&requests, TAP)[0].get("noteRoot"),
        None,
        "{requests:?}"
    );
}

/// A field read through the probe goes with the frame of the window its
/// root is drawn in, normalized like the box; not with the root's own box.
#[tokio::test]
async fn a_field_read_through_the_probe_sends_its_windows_frame() {
    let field = input("two", "", "Pears", [40.0, 600.0, 320.0, 40.0]);
    let mut root = element(
        "ComposeView",
        "",
        "",
        [40.0, 500.0, 320.0, 200.0],
        vec![field],
    );
    // a dialog's window, with an origin of its own
    root.window_frame = Some(smix_screen::Rect {
        x: 40.0,
        y: 200.0,
        w: 320.0,
        h: 400.0,
    });
    let probe = element(
        "SemanticsRoots",
        "",
        "",
        [0.0, 0.0, 400.0, 800.0],
        vec![root],
    );
    let screen = element(
        "android.view.WindowRoot",
        "",
        "",
        [0.0, 0.0, 400.0, 800.0],
        vec![probe],
    );
    let (r, _) = runner_of(Scene::still(Platform::Android, vec![screen], "two").noting());
    fill(Platform::Android, &r, &label("Pears"))
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    let requests = asked(&r);
    let taps = bodies(&requests, TAP);
    assert_eq!(
        taps[0]["noteField"],
        json!([0.1, 0.75, 0.8, 0.05]),
        "{requests:?}"
    );
    assert_eq!(
        taps[0]["noteRoot"],
        json!([0.1, 0.25, 0.8, 0.5]),
        "{requests:?}"
    );
}

#[tokio::test]
async fn a_name_the_second_reading_gives_says_whether_two_fields_have_it() {
    let platform = Platform::Android;
    let bare = |y: f64| {
        vec![
            input("one", "", "", [40.0, y, 300.0, 40.0]),
            input("two", "", "", [40.0, y + 60.0, 300.0, 40.0]),
        ]
    };
    let mut scene = Scene::still(platform, bare(300.0), "one").after_the_tap(twins(300.0));
    scene.values = vec![("one", "1"), ("two", "5")];
    let (r, values) = runner_of(scene);
    fill(platform, &r, &text("1"))
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(values.lock().unwrap()["one"], "abcdef");
    let requests = asked(&r);
    for route in TYPING {
        let tapped = &bodies(&requests, route)[0]["tapped"];
        assert_eq!(tapped["identifier"], "quantity", "{route}");
        assert_eq!(tapped["shared"], json!(true), "{route}");
    }
}

#[tokio::test]
async fn a_runner_that_answers_no_number_is_sent_none() {
    let (r, _) = runner_of(Scene::still(Platform::Android, wrapped(), "two"));
    fill(Platform::Android, &r, &label("Pears"))
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    let requests = asked(&r);
    assert!(!bodies(&requests, TAP)[0]["noteField"].is_null());
    let mut sent = 0;
    for route in TYPING {
        for body in bodies(&requests, route) {
            assert_eq!(body.get("fieldNote"), None, "{route}: {body}");
            sent += 1;
        }
    }
    assert_eq!(sent, 2, "{requests:?}");
}

#[tokio::test]
async fn a_fill_at_a_place_asks_for_a_note_at_the_point_and_sends_its_number() {
    let at = (0.5, 0.5);
    let rows = vec![input("one", "", "", [40.0, 380.0, 300.0, 40.0])];
    let (r, values) = runner_of(Scene::still(Platform::Android, rows, "one").noting());
    let read = driver(Platform::Android, &r)
        .fill_at(
            at,
            "abcdef",
            &TypedAsk::default(),
            true,
            Entry::Type,
            PlaceTap::Make,
        )
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(read.focus_judged(), Some(FocusJudged::InBox));
    assert_eq!(values.lock().unwrap()["one"], "abcdef");
    let requests = asked(&r);
    assert_eq!(
        bodies(&requests, TAP)[0]["noteField"],
        json!([0.5, 0.5, 0.0, 0.0])
    );
    for route in TYPING {
        let sent = bodies(&requests, route);
        assert_eq!(sent.len(), 1, "{route}: {requests:?}");
        assert_eq!(sent[0]["fieldNote"], json!(1), "{route}");
    }
    // a tap the caller made has no note to send
    let (r, _) = runner_of(
        Scene::still(
            Platform::Android,
            vec![input("one", "", "", [40.0, 380.0, 300.0, 40.0])],
            "one",
        )
        .noting(),
    );
    driver(Platform::Android, &r)
        .fill_at(
            at,
            "abcdef",
            &TypedAsk::default(),
            false,
            Entry::Type,
            PlaceTap::Made,
        )
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    let requests = asked(&r);
    assert_eq!(count(&requests, TAP), 0);
    assert_eq!(bodies(&requests, "/input-text")[0].get("fieldNote"), None);
}

#[tokio::test]
async fn a_tap_that_is_no_fill_asks_for_no_note() {
    let view = screen(vec![field(None)]);
    let r = stand_in(&view, &field(None), &[]);
    driver(Platform::Android, &r)
        .tap_at_norm_coord(0.5, 0.5)
        .await
        .expect("tapped");
    driver(Platform::Android, &r)
        .tap_for(&id("email"), None, Duration::ZERO)
        .await
        .expect("tapped");
    let requests = asked(&r);
    let taps = bodies(&requests, TAP);
    assert_eq!(taps.len(), 2, "{requests:?}");
    for tap in taps {
        assert_eq!(tap.get("noteField"), None, "{tap}");
    }
}

/// Two rows with one identifier, the first at `y`.
fn twins(y: f64) -> Vec<smix_screen::A11yNode> {
    vec![
        input("one", "quantity", "Apples", [40.0, y, 300.0, 40.0]),
        input("two", "quantity", "Pears", [40.0, y + 60.0, 300.0, 40.0]),
    ]
}

#[tokio::test]
async fn a_twin_the_keyboard_panned_after_the_second_reading_is_kept_by_the_note() {
    let scene =
        Scene::still(Platform::Android, twins(600.0), "two").pans_after_the_reading(twins(300.0));
    // the place the host read again is from before the pan, so without the
    // note the runner refuses the field the tap reached
    let (r, values) = runner_of(scene.clone());
    let e = fill(Platform::Android, &r, &label("Pears"))
        .await
        .expect_err("refused without a note");
    assert_eq!(e.code, FailureCode::ElementNotFound);
    assert_eq!(values.lock().unwrap().get("two"), None);
    let (r, values) = runner_of(scene.noting());
    let read = fill(Platform::Android, &r, &label("Pears"))
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(read.focus_judged(), Some(FocusJudged::InBox));
    let values = values.lock().unwrap();
    assert_eq!(values.get("two").map(String::as_str), Some("abcdef"));
    assert_eq!(values.get("one"), None);
    let requests = asked(&r);
    for route in TYPING {
        let sent = bodies(&requests, route);
        assert_eq!(sent.len(), 1, "{route}: {requests:?}");
        assert_eq!(sent[0]["tapped"]["shared"], json!(true), "{route}");
        // the target the clear left is sent with the same note
        assert_eq!(sent[0]["fieldNote"], json!(1), "{route}");
    }
}
