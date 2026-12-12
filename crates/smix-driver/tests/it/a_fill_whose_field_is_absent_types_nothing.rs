//! A fill that names a field the screen does not hold types nothing.
//!
//! An iOS `fill` with a plain `text:` selector went straight to the
//! runner, which looked for a typable element with that text once, and
//! when there was none focused the first typable element on screen and
//! typed there. The caller named one field and the text went into
//! another, reported as success. The field is now looked for on the host
//! the way a tap looks for its target, for as long as a tap looks, and a
//! miss is a not-found failure that carries the screen — before any
//! request that could type.
//!
//! The form that names no field (`focused`) is the one that types where
//! focus is, and so is the key-events mode; neither looks for anything.

use std::time::Instant;

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, SimctlDriver, TapLook};
use smix_error::FailureCode;
use smix_screen::{A11yNode, Rect};
use smix_selector::{Modifiers, Pattern, Selector, True};
use smix_selector_resolver::failure::ExpectationFailure;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub(crate) fn node(
    label: Option<&str>,
    raw: &str,
    bounds: Rect,
    children: Vec<A11yNode>,
) -> A11yNode {
    A11yNode {
        visible_bounds: None,
        touch_bounds: None,
        hittable: None,
        window: None,
        unreadable_windows: None,
        raw_type: raw.into(),
        element_type_raw: 1,
        role: None,
        identifier: None,
        label: label.map(String::from),
        title: None,
        placeholder_value: None,
        value: None,
        text: None,
        bounds,
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children,
    }
}

/// A screen with one text field, labelled "Password", under a heading
/// spelled near enough to "Email" to be suggested for it.
fn screen_with_password() -> A11yNode {
    let rect = |x, y, w, h| Rect { x, y, w, h };
    let heading = node(
        Some("E-mail"),
        "staticText",
        rect(40.0, 100.0, 300.0, 30.0),
        vec![],
    );
    let field = node(
        Some("Password"),
        "textField",
        rect(40.0, 200.0, 300.0, 44.0),
        vec![],
    );
    let whole = rect(0.0, 0.0, 390.0, 844.0);
    node(None, "application", whole, vec![heading, field])
}

pub(crate) fn text(t: &str) -> Selector {
    Selector::Text {
        text: Pattern::text(t),
        modifiers: Modifiers::default(),
    }
}

fn focused() -> Selector {
    Selector::Focused {
        focused: True(true),
    }
}

pub(crate) fn ok_body() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({"tree": null, "stages": null}))
}

/// A runner whose screen holds the password field and which answers a tap,
/// a fill and a clear.
async fn runner() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(screen_with_password()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/tap-at-norm-coord"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true,
            "chain": [{"identifier": "", "label": "Password",
                       "frame": {"x": 40.0, "y": 200.0, "w": 300.0, "h": 44.0}}]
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

/// Every request the runner received, as `(path, body)`.
pub(crate) async fn asked(server: &MockServer) -> Vec<(String, serde_json::Value)> {
    server
        .received_requests()
        .await
        .expect("recording is on")
        .iter()
        .map(|r| {
            let body = serde_json::from_slice(&r.body).unwrap_or(serde_json::Value::Null);
            (r.url.path().to_string(), body)
        })
        .collect()
}

pub(crate) fn count(asked: &[(String, serde_json::Value)], route: &str) -> usize {
    asked.iter().filter(|(p, _)| p == route).count()
}

pub(crate) fn ios(server: &MockServer) -> SimctlDriver {
    SimctlDriver::new(HttpRunnerClient::with_base(server.uri()))
}

/// The miss is not-found, names the selector, carries the screen, and came
/// after the tap table's bound for a tree selector.
fn assert_a_miss(f: &ExpectationFailure, began: Instant) {
    assert_eq!(f.code, FailureCode::ElementNotFound, "{}", f.message);
    assert_eq!(f.selector, Some(text("Email")));
    assert!(
        f.message.contains(r#"text="Email""#) && !f.message.contains("fallback"),
        "the message is not said of the selector the caller wrote: {}",
        f.message
    );
    let labels: Vec<_> = f
        .visible_elements
        .iter()
        .filter_map(|e| e.name.as_deref())
        .collect();
    assert!(
        labels.contains(&"Password"),
        "the failure does not carry the screen: {labels:?}"
    );
    assert!(
        f.suggestions.iter().any(|s| s.contains("E-mail")),
        "the near miss is not suggested: {:?}",
        f.suggestions
    );
    let bound = TapLook::Tree.default_bound();
    assert!(
        began.elapsed() >= bound,
        "gave up after {:?}, before the tap table's {bound:?}",
        began.elapsed()
    );
}

#[tokio::test]
async fn an_ios_fill_of_an_absent_field_fails_and_sends_nothing_to_type() {
    let server = runner().await;
    let began = Instant::now();
    let f = ios(&server)
        .fill(&text("Email"), "secret", None, true)
        .await
        .expect_err("the field is not on screen");
    assert_a_miss(&f, began);
    let asked = asked(&server).await;
    assert_eq!(count(&asked, "/fill"), 0, "{asked:?}");
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 0, "{asked:?}");
    assert!(
        count(&asked, "/tree") >= 1,
        "the field was never looked for"
    );
}

#[tokio::test]
async fn an_ios_clear_of_an_absent_field_fails_and_sends_nothing_to_clear() {
    let server = runner().await;
    let began = Instant::now();
    let f = ios(&server)
        .clear(&text("Email"), None)
        .await
        .expect_err("the field is not on screen");
    assert_a_miss(&f, began);
    let asked = asked(&server).await;
    assert_eq!(count(&asked, "/clear"), 0, "{asked:?}");
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 0, "{asked:?}");
    assert!(
        count(&asked, "/tree") >= 1,
        "the field was never looked for"
    );
}

#[tokio::test]
async fn an_ios_fill_of_a_field_on_screen_taps_it_then_types_where_focus_is() {
    let server = runner().await;
    ios(&server)
        .fill(&text("Password"), "secret", None, true)
        .await
        .expect("the field is on screen");
    let asked = asked(&server).await;
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 1, "{asked:?}");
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

#[tokio::test]
async fn an_ios_clear_of_a_field_on_screen_taps_it_then_clears_where_focus_is() {
    let server = runner().await;
    ios(&server)
        .clear(&text("Password"), None)
        .await
        .expect("the field is on screen");
    let asked = asked(&server).await;
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 1, "{asked:?}");
    let clears: Vec<_> = asked.iter().filter(|(p, _)| p == "/clear").collect();
    assert_eq!(clears.len(), 1, "{asked:?}");
    assert_eq!(
        clears[0].1["selector"],
        serde_json::json!({"focused": true})
    );
}

#[tokio::test]
async fn an_ios_fill_that_names_no_field_types_where_focus_is_and_looks_for_nothing() {
    let server = runner().await;
    ios(&server)
        .fill(&focused(), "secret", None, true)
        .await
        .expect("focused fill");
    let asked = asked(&server).await;
    let paths: Vec<_> = asked.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["/fill"]);
    assert_eq!(asked[0].1["selector"], serde_json::json!({"focused": true}));
}

#[tokio::test]
async fn an_ios_fill_in_key_events_mode_types_where_focus_is_and_looks_for_nothing() {
    let server = runner().await;
    let mut d = ios(&server);
    d.set_force_key_events(true);
    d.fill(&text("Email"), "secret", None, true)
        .await
        .expect("key-events fill");
    let asked = asked(&server).await;
    let paths: Vec<_> = asked.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["/fill"]);
    assert_eq!(asked[0].1["selector"], serde_json::json!({"focused": true}));
}

#[tokio::test]
async fn an_android_fill_of_an_absent_field_fails_the_same_way() {
    let server = runner().await;
    let began = Instant::now();
    let f = AndroidDriver::new(HttpRunnerClient::with_base(server.uri()))
        .fill(&text("Email"), "secret", None, true)
        .await
        .expect_err("the field is not on screen");
    assert_a_miss(&f, began);
    let asked = asked(&server).await;
    assert_eq!(count(&asked, "/input-text"), 0, "{asked:?}");
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 0, "{asked:?}");
}
