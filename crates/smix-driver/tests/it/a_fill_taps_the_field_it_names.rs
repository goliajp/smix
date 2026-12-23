//! Which element an iOS fill taps for focus before it types.
//!
//! The key-events mode looks for and taps the same field; its keys can
//! still go to another one, when the focus was not seen there. Plain
//! `text:` under that mode once typed where focus was without looking.
//!
//! A heading and a field can carry the same words. The tap's resolver
//! prefers buttons, links and cells and has no reason to pick the field,
//! so a fill aimed at the heading moved focus nowhere and typed into the
//! field that still held it. A fill or clear prefers the match that takes
//! text when one does.

use smix_driver::{Driver, looked::FOCUS_AFTER_TAP};
use smix_screen::{A11yNode, Rect};

use super::a_fill_whose_field_is_absent_types_nothing::{
    Runner, asked, count, ios, node, runner_showing, text,
};
use crate::text_tap_fixture;

const HEADING: Rect = Rect {
    x: 40.0,
    y: 100.0,
    w: 300.0,
    h: 30.0,
};
const FIELD: Rect = Rect {
    x: 40.0,
    y: 400.0,
    w: 300.0,
    h: 44.0,
};

/// A static "Email" heading above a text field labelled "Email" whose
/// identifier is `email`.
fn heading_above_field() -> A11yNode {
    let heading = node(Some("Email"), "staticText", HEADING, vec![]);
    let mut field = node(Some("Email"), "textField", FIELD, vec![]);
    field.identifier = Some("email".into());
    let screen = Rect {
        x: 0.0,
        y: 0.0,
        w: 390.0,
        h: 844.0,
    };
    node(None, "application", screen, vec![heading, field])
}

/// A runner showing [`heading_above_field`]; a tap anywhere reports the
/// field as what it landed in, so the judgment below is the aim alone.
fn runner() -> Runner {
    runner_showing(
        &heading_above_field(),
        serde_json::json!({
            "ok": true,
            "chain": [{"identifier": "email", "label": "Email",
                       "frame": {"x": FIELD.x, "y": FIELD.y, "w": FIELD.w, "h": FIELD.h}}]
        }),
    )
}

/// The height, in the screen's normalised space, of the one tap sent.
fn tapped_at(server: &Runner) -> f64 {
    tapped_point(server)[1]
}

/// The place of the one tap sent.
fn tapped_point(server: &Runner) -> [f64; 2] {
    let asked = asked(server);
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 1, "{asked:?}");
    let (_, body) = asked
        .iter()
        .find(|(p, _)| p == "/tap-at-norm-coord")
        .expect("one tap");
    ["nx", "ny"].map(|n| body[n].as_f64().expect("a tap names its place"))
}

fn inside(ny: f64, r: Rect) -> bool {
    let y = ny * 844.0;
    y >= r.y && y <= r.y + r.h
}

#[tokio::test]
async fn a_fill_of_words_a_heading_and_a_field_share_taps_the_field() {
    let server = runner();
    ios(&server)
        .fill(
            &text("Email"),
            "ada@example.com",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect("the field is on screen");
    let ny = tapped_at(&server);
    assert!(
        inside(ny, FIELD),
        "tapped at y={}, not the field",
        ny * 844.0
    );
    let requests = asked(&server);
    assert_eq!(count(&requests, "/fill"), 1, "{requests:?}");
    let body = &requests
        .iter()
        .find(|(route, _)| route == "/fill")
        .unwrap()
        .1;
    assert_eq!(body["tapped"]["identifier"], "email");
    assert_eq!(body["tapped"]["label"], "Email");
    // the place the touch was sent to, beside the name
    let point = body["tapped"]["point"].as_array().expect("a point");
    let y = point[1].as_f64().expect("a number");
    assert!(
        inside(y, FIELD),
        "tapped.point y={}, not the field",
        y * 844.0
    );
    assert_eq!(body["focusBoundMs"], FOCUS_AFTER_TAP.as_millis() as u64);
}

#[tokio::test]
async fn a_clear_of_words_a_heading_and_a_field_share_taps_the_field() {
    let server = runner();
    ios(&server)
        .clear(
            &text("Email"),
            &smix_driver::TypedAsk::default(),
            None,
            smix_driver::TargetLook::usual(),
        )
        .await
        .expect("the field is on screen");
    let ny = tapped_at(&server);
    assert!(
        inside(ny, FIELD),
        "tapped at y={}, not the field",
        ny * 844.0
    );
}

#[tokio::test]
async fn android_fill_set_and_clear_prefer_the_field_over_a_text_only_heading() {
    use smix_driver::{Platform, ReadOutcome, TypedAsk};
    use std::time::Duration;
    use text_tap_fixture::{cleared, driver, field, heading, matched, ok, screen, stand_in};

    let field = field(None);
    let view = screen(vec![heading(Platform::Android), field.clone()]);
    let selector = text("Email");
    let ask = TypedAsk::default();
    let look = Duration::ZERO;
    for verb in ["fill", "set", "clear"] {
        let r = stand_in(
            &view,
            &field,
            &[
                ("/input-text", ok(matched())),
                ("/clear-text", ok(cleared())),
            ],
        );
        let d = driver(Platform::Android, &r);
        match verb {
            "fill" => assert_eq!(
                d.fill_for(&selector, "abcdef", &ask, None, true, look)
                    .await
                    .unwrap()
                    .read_outcome(),
                ReadOutcome::Matched
            ),
            "set" => assert_eq!(
                d.set_text(&selector, "abcdef", &ask, None, true, look)
                    .await
                    .unwrap()
                    .read_outcome(),
                ReadOutcome::Matched
            ),
            "clear" => assert_eq!(
                d.clear(&selector, &smix_driver::TypedAsk::default(), None, look)
                    .await
                    .unwrap()
                    .after,
                smix_driver::ClearRead::Matched
            ),
            _ => unreachable!(),
        }
        let y = tapped_at(&r) * 800.0;
        assert_eq!(y, field.bounds.y + field.bounds.h / 2.0, "{verb}");
        assert!(
            !(text_tap_fixture::HEADING.y
                ..=text_tap_fixture::HEADING.y + text_tap_fixture::HEADING.h)
                .contains(&y),
            "{verb}"
        );
        let requests = asked(&r);
        assert_eq!(count(&requests, "/clear-text"), 1, "{verb}: {requests:?}");
        assert_eq!(
            count(&requests, "/input-text"),
            usize::from(verb != "clear"),
            "{verb}: {requests:?}"
        );
        for (route, body) in requests
            .iter()
            .filter(|(p, _)| matches!(p.as_str(), "/input-text" | "/clear-text"))
        {
            assert_eq!(
                body["tapped"],
                serde_json::json!({"identifier": "email", "label": "Email",
                    "point": tapped_point(&r)}),
                "{verb} {route}"
            );
            if route == "/input-text" {
                assert_eq!(
                    body["method"],
                    if verb == "set" { "setText" } else { "type" }
                );
            }
        }
    }
}

#[tokio::test]
async fn a_fill_by_text_in_key_events_mode_taps_the_field_then_names_it_to_the_runner() {
    let server = runner();
    let mut d = ios(&server);
    d.set_force_key_events(true);
    d.fill(
        &text("Email"),
        "ada@example.com",
        &smix_driver::TypedAsk::default(),
        None,
        true,
    )
    .await
    .expect("key-events fill by text");
    let ny = tapped_at(&server);
    assert!(
        inside(ny, FIELD),
        "tapped at y={}, not the field",
        ny * 844.0
    );
    let asked = asked(&server);
    let fills: Vec<_> = asked.iter().filter(|(p, _)| p == "/fill").collect();
    assert_eq!(fills.len(), 1, "{asked:?}");
    assert_eq!(fills[0].1["selector"], serde_json::json!({"focused": true}));
    assert_eq!(fills[0].1["tapped"]["identifier"], "email");
    assert!(fills[0].1["tapped"]["point"].is_array(), "{:?}", fills[0].1);
    assert_eq!(
        fills[0].1["focusBoundMs"],
        FOCUS_AFTER_TAP.as_millis() as u64
    );
    let tap_at = asked
        .iter()
        .position(|(p, _)| p == "/tap-at-norm-coord")
        .expect("a tap");
    let fill_at = asked
        .iter()
        .position(|(p, _)| p == "/fill")
        .expect("a fill");
    assert!(tap_at < fill_at, "typed before the field was tapped");
    let modes = server.1.modes();
    assert_eq!(
        modes[fill_at].as_deref(),
        Some("key-events"),
        "the fill did not carry the mode: {modes:?}"
    );
}

/// A static "Notes" heading above a multi-line field labelled "Notes";
/// iOS reports the field's type as `textView`, not `textField`.
fn heading_above_text_view() -> A11yNode {
    let heading = node(Some("Notes"), "staticText", HEADING, vec![]);
    let field = node(Some("Notes"), "textView", FIELD, vec![]);
    let screen = Rect {
        x: 0.0,
        y: 0.0,
        w: 390.0,
        h: 844.0,
    };
    node(None, "application", screen, vec![heading, field])
}

#[tokio::test]
async fn a_fill_of_words_a_heading_and_a_text_view_share_taps_the_text_view() {
    let server = runner_showing(
        &heading_above_text_view(),
        serde_json::json!({
            "ok": true,
            "chain": [{"identifier": "", "label": "Notes",
                       "frame": {"x": FIELD.x, "y": FIELD.y, "w": FIELD.w, "h": FIELD.h}}]
        }),
    );
    ios(&server)
        .fill(
            &text("Notes"),
            "call back on monday",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect("the text view is on screen");
    let ny = tapped_at(&server);
    assert!(
        inside(ny, FIELD),
        "tapped at y={}, not the text view",
        ny * 844.0
    );
    let asked = asked(&server);
    assert_eq!(count(&asked, "/fill"), 1, "{asked:?}");
}
