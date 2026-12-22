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
//! A fill of `focused` types where focus already is. Key-events mode
//! changes how characters are sent and still looks for a named field.

use std::time::{Duration, Instant};

use smix_driver::settle::Settle;
use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, SimctlDriver, TargetLook};
use smix_error::FailureCode;
use smix_screen::{A11yNode, Rect};
use smix_selector::{Modifiers, Pattern, Selector, True};
use smix_selector_resolver::failure::ExpectationFailure;

use crate::plain_runner::{Answer, Asked};

/// A stand-in runner's port and what it was asked.
pub(crate) type Runner = (u16, Asked);

pub(crate) fn node(
    label: Option<&str>,
    raw: &str,
    bounds: Rect,
    children: Vec<A11yNode>,
) -> A11yNode {
    A11yNode {
        visible_bounds: None,
        touch_bounds: None,
        drawing_order: None,
        takes_touches: None,
        hittable: None,
        window: None,
        unreadable_windows: None,
        unreadable_application_windows: None,
        window_frame: None,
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

pub(crate) fn ok_body() -> Answer {
    Answer::new(
        "200 OK",
        serde_json::json!({"tree": null, "stages": null}).to_string(),
    )
}

/// A runner that shows `tree`, answers a tap with `tapped`, a fill and a
/// clear with ok, and any other route with 404.
pub(crate) fn runner_showing(tree: &A11yNode, tapped: serde_json::Value) -> Runner {
    let paths = [
        (
            "/tree",
            Answer::new("200 OK", serde_json::to_string(tree).expect("a tree")),
        ),
        (
            "/tap-at-norm-coord",
            Answer::new("200 OK", tapped.to_string()),
        ),
        ("/fill", ok_body()),
        ("/clear", ok_body()),
    ];
    crate::plain_runner::runner(&paths, Answer::new("404 Not Found", ""))
}

/// A runner whose screen holds the password field and which answers a tap,
/// a fill and a clear.
pub(crate) fn runner() -> Runner {
    runner_showing(
        &screen_with_password(),
        serde_json::json!({
            "ok": true,
            "chain": [{"identifier": "", "label": "Password",
                       "frame": {"x": 40.0, "y": 200.0, "w": 300.0, "h": 44.0}}]
        }),
    )
}

/// Every request the runner received, as `(path, body)`.
pub(crate) fn asked(runner: &Runner) -> Vec<(String, serde_json::Value)> {
    runner.1.lock().expect("log").clone()
}

pub(crate) fn count(asked: &[(String, serde_json::Value)], route: &str) -> usize {
    asked.iter().filter(|(p, _)| p == route).count()
}

pub(crate) fn base(runner: &Runner) -> String {
    format!("http://127.0.0.1:{}", runner.0)
}

pub(crate) fn ios(runner: &Runner) -> SimctlDriver {
    SimctlDriver::new(HttpRunnerClient::with_base(base(runner)))
}

/// The miss is not-found, names the selector, carries the screen, and came
/// after the tap table's bound for a tree selector.
pub(crate) fn assert_a_miss(f: &ExpectationFailure, began: tokio::time::Instant) {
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
    let bound = TargetLook::Tree.default_bound();
    assert!(
        began.elapsed() >= bound,
        "gave up after {:?}, before the tap table's {bound:?}",
        began.elapsed()
    );
}

#[tokio::test(start_paused = true)]
async fn an_ios_fill_of_an_absent_field_fails_and_sends_nothing_to_type() {
    crate::time_runs_faster::time_runs_faster();
    let server = runner();
    let began = tokio::time::Instant::now();
    let f = ios(&server)
        .fill(
            &text("Email"),
            "secret",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect_err("the field is not on screen");
    assert_a_miss(&f, began);
    let asked = asked(&server);
    assert_eq!(count(&asked, "/fill"), 0, "{asked:?}");
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 0, "{asked:?}");
    assert!(
        count(&asked, "/tree") >= 1,
        "the field was never looked for"
    );
}

#[tokio::test(start_paused = true)]
async fn an_ios_clear_of_an_absent_field_fails_and_sends_nothing_to_clear() {
    crate::time_runs_faster::time_runs_faster();
    let server = runner();
    let began = tokio::time::Instant::now();
    let f = ios(&server)
        .clear(
            &text("Email"),
            &smix_driver::TypedAsk::default(),
            None,
            smix_driver::TargetLook::usual(),
        )
        .await
        .expect_err("the field is not on screen");
    assert_a_miss(&f, began);
    let asked = asked(&server);
    assert_eq!(count(&asked, "/clear"), 0, "{asked:?}");
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 0, "{asked:?}");
    assert!(
        count(&asked, "/tree") >= 1,
        "the field was never looked for"
    );
}

#[tokio::test]
async fn an_ios_fill_of_a_field_on_screen_taps_it_then_types_where_focus_is() {
    let server = runner();
    ios(&server)
        .fill(
            &text("Password"),
            "secret",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect("the field is on screen");
    let asked = asked(&server);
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
    let server = runner();
    ios(&server)
        .clear(
            &text("Password"),
            &smix_driver::TypedAsk::default(),
            None,
            smix_driver::TargetLook::usual(),
        )
        .await
        .expect("the field is on screen");
    let asked = asked(&server);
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
    let server = runner();
    ios(&server)
        .fill(
            &focused(),
            "secret",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect("focused fill");
    let asked = asked(&server);
    let paths: Vec<_> = asked.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["/fill"]);
    assert_eq!(asked[0].1["selector"], serde_json::json!({"focused": true}));
}

#[tokio::test(start_paused = true)]
async fn an_ios_fill_in_key_events_mode_looks_for_its_field_and_a_miss_types_nothing() {
    crate::time_runs_faster::time_runs_faster();
    let server = runner();
    let mut d = ios(&server);
    d.set_force_key_events(true);
    let began = tokio::time::Instant::now();
    let f = d
        .fill(
            &text("Email"),
            "secret",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect_err("the mode changes how the text is sent, not where");
    assert_a_miss(&f, began);
    assert_eq!(count(&asked(&server), "/fill"), 0);
}

#[tokio::test(start_paused = true)]
async fn an_android_fill_of_an_absent_field_fails_the_same_way() {
    crate::time_runs_faster::time_runs_faster();
    let server = runner();
    let began = tokio::time::Instant::now();
    let f = AndroidDriver::new(HttpRunnerClient::with_base(base(&server)))
        .fill(
            &text("Email"),
            "secret",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect_err("the field is not on screen");
    assert_a_miss(&f, began);
    let asked = asked(&server);
    assert_eq!(count(&asked, "/input-text"), 0, "{asked:?}");
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 0, "{asked:?}");
}

/// A runner whose screen has no password field for two reads and holds it
/// from the third on.
fn runner_with_a_late_field() -> Runner {
    let mut before = screen_with_password();
    before.children.truncate(1);
    let tree = |t: &A11yNode| Answer::new("200 OK", serde_json::to_string(t).expect("a tree"));
    let ok = |body: &str| Answer::new("200 OK", body);
    let paths = [
        ("/tree", tree(&before)),
        ("/tree", tree(&before)),
        ("/tree", tree(&screen_with_password())),
        (
            "/display",
            ok(r#"{"width":390,"height":844,"pixelsPerPoint":1.0}"#),
        ),
        (
            "/tap-at-norm-coord",
            ok(
                r#"{"ok":true,"chain":[{"identifier":"","label":"Password","frame":{"x":40.0,"y":200.0,"w":300.0,"h":44.0}}]}"#,
            ),
        ),
        ("/fill", ok_body()),
        ("/input-text", ok(r#"{"ok":true,"status":"ok"}"#)),
        ("/clear-text", ok(r#"{"ok":true,"status":"ok"}"#)),
    ];
    crate::plain_runner::runner(&paths, Answer::new("404 Not Found", ""))
}

/// In key-events mode a fill given its bound looks once when told zero and
/// types nothing, and types once into a field that comes within it.
async fn a_key_events_fill_looks_for_its_bound(
    driving: impl Fn(&Runner) -> Box<dyn Driver>,
    typing: &str,
) -> Vec<(String, serde_json::Value)> {
    let server = runner_with_a_late_field();
    let began = Instant::now();
    let f = driving(&server)
        .fill_for(
            &text("Password"),
            "secret",
            &smix_driver::TypedAsk::default(),
            None,
            true,
            Duration::ZERO,
        )
        .await
        .expect_err("not there at the first look");
    assert_eq!(f.code, FailureCode::ElementNotFound, "{}", f.message);
    assert!(began.elapsed() < Duration::from_secs(2));
    let sent = asked(&server);
    assert_eq!(count(&sent, "/tree"), 1, "{sent:?}");
    assert_eq!(count(&sent, typing), 0, "{sent:?}");
    assert_eq!(count(&sent, "/tap-at-norm-coord"), 0, "{sent:?}");
    assert_eq!(
        count(&sent, "/clear-text") + count(&sent, "/clear"),
        0,
        "{sent:?}"
    );

    let server = runner_with_a_late_field();
    driving(&server)
        .fill_for(
            &text("Password"),
            "secret",
            &smix_driver::TypedAsk::default(),
            None,
            true,
            Duration::from_secs(2),
        )
        .await
        .expect("there from the third read");
    let sent = asked(&server);
    assert_eq!(count(&sent, typing), 1, "{sent:?}");
    let typed_at = sent.iter().position(|(p, _)| p == typing).expect("typed");
    assert_eq!(count(&sent, "/tree"), 3, "{sent:?}");
    assert_eq!(count(&sent[..typed_at], "/tree"), 3, "{sent:?}");
    let tapped_at = sent
        .iter()
        .position(|(p, _)| p == "/tap-at-norm-coord")
        .expect("tapped");
    assert!(tapped_at < typed_at, "{sent:?}");
    let modes = server.1.modes();
    assert_eq!(modes[typed_at].as_deref(), Some("key-events"), "{modes:?}");
    sent
}

#[tokio::test]
async fn an_ios_key_events_fill_looks_for_its_bound() {
    let driving = |server: &Runner| -> Box<dyn Driver> {
        let mut d = ios(server);
        d.set_force_key_events(true);
        d.set_settle(Settle::new(Duration::ZERO, 1));
        Box::new(d)
    };
    a_key_events_fill_looks_for_its_bound(driving, "/fill").await;
}

#[tokio::test]
async fn an_android_key_events_fill_looks_for_its_bound() {
    let driving = |server: &Runner| -> Box<dyn Driver> {
        let mut d = AndroidDriver::new(HttpRunnerClient::with_base(base(server)));
        d.set_force_key_events(true);
        d.set_settle(Settle::new(Duration::ZERO, 1));
        Box::new(d)
    };
    let sent = a_key_events_fill_looks_for_its_bound(driving, "/input-text").await;
    let body = |route| &sent.iter().find(|(p, _)| p == route).expect(route).1;
    let close = |actual: &serde_json::Value, wanted: f64| {
        assert!((actual.as_f64().expect("a coordinate") - wanted).abs() < 1e-9);
    };
    let tap = body("/tap-at-norm-coord");
    close(&tap["nx"], 190.0 / 390.0);
    close(&tap["ny"], 222.0 / 844.0);
    for route in ["/clear-text", "/input-text"] {
        let rect = body(route)["focusRect"].as_array().expect("a focus rect");
        assert_eq!(rect.len(), 4);
        for (actual, wanted) in
            rect.iter()
                .zip([40.0 / 390.0, 200.0 / 844.0, 300.0 / 390.0, 44.0 / 844.0])
        {
            close(actual, wanted);
        }
    }
}
