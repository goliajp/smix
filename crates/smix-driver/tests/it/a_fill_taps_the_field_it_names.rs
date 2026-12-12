//! Which element an iOS fill taps for focus before it types.
//!
//! Under the key-events mode a selector that is not plain text (`id:`,
//! `label:`, `role:`) is tapped first and the text then goes where focus
//! is, as it always was; only plain text types where focus is without
//! looking.
//!
//! A heading and a field can carry the same words. The tap's resolver
//! prefers buttons, links and cells and has no reason to pick the field,
//! so a fill aimed at the heading moved focus nowhere and typed into the
//! field that still held it. A fill or clear prefers the match that takes
//! text when one does.

use smix_driver::Driver;
use smix_screen::{A11yNode, Rect};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::a_fill_whose_field_is_absent_types_nothing::{asked, count, ios, node, ok_body, text};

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
async fn runner() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(heading_above_field()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/tap-at-norm-coord"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true,
            "chain": [{"identifier": "email", "label": "Email",
                       "frame": {"x": FIELD.x, "y": FIELD.y, "w": FIELD.w, "h": FIELD.h}}]
        })))
        .mount(&server)
        .await;
    for route in ["/fill", "/clear"] {
        Mock::given(method("POST"))
            .and(path(route))
            .respond_with(ok_body())
            .mount(&server)
            .await;
    }
    server
}

/// The height, in the screen's normalised space, of the one tap sent.
async fn tapped_at(server: &MockServer) -> f64 {
    let asked = asked(server).await;
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 1, "{asked:?}");
    let (_, body) = asked
        .iter()
        .find(|(p, _)| p == "/tap-at-norm-coord")
        .expect("one tap");
    body["ny"].as_f64().expect("a tap names its height")
}

fn inside(ny: f64, r: Rect) -> bool {
    let y = ny * 844.0;
    y >= r.y && y <= r.y + r.h
}

#[tokio::test]
async fn a_fill_of_words_a_heading_and_a_field_share_taps_the_field() {
    let server = runner().await;
    ios(&server)
        .fill(&text("Email"), "ada@example.com", None, true)
        .await
        .expect("the field is on screen");
    let ny = tapped_at(&server).await;
    assert!(
        inside(ny, FIELD),
        "tapped at y={}, not the field",
        ny * 844.0
    );
}

#[tokio::test]
async fn a_clear_of_words_a_heading_and_a_field_share_taps_the_field() {
    let server = runner().await;
    ios(&server)
        .clear(&text("Email"), None)
        .await
        .expect("the field is on screen");
    let ny = tapped_at(&server).await;
    assert!(
        inside(ny, FIELD),
        "tapped at y={}, not the field",
        ny * 844.0
    );
}

#[tokio::test]
async fn a_fill_by_id_in_key_events_mode_taps_the_field_then_types_where_focus_is() {
    let server = runner().await;
    let mut d = ios(&server);
    d.set_force_key_events(true);
    let id = smix_selector::Selector::Id {
        id: "email".into(),
        modifiers: smix_selector::Modifiers::default(),
    };
    d.fill(&id, "ada@example.com", None, true)
        .await
        .expect("key-events fill by id");
    let ny = tapped_at(&server).await;
    assert!(
        inside(ny, FIELD),
        "tapped at y={}, not the field",
        ny * 844.0
    );
    let asked = asked(&server).await;
    let fills: Vec<_> = asked.iter().filter(|(p, _)| p == "/fill").collect();
    assert_eq!(fills.len(), 1, "{asked:?}");
    assert_eq!(fills[0].1["selector"], serde_json::json!({"focused": true}));
    let tap_at = asked
        .iter()
        .position(|(p, _)| p == "/tap-at-norm-coord")
        .expect("a tap");
    let fill_at = asked
        .iter()
        .position(|(p, _)| p == "/fill")
        .expect("a fill");
    assert!(tap_at < fill_at, "typed before the field was tapped");
}
