//! On Android, `--force-key-events` changes how the characters are sent,
//! never which field they go to.
//!
//! The mode made AndroidDriver skip resolving the named field and type
//! into whatever held focus: a field id that was not on screen passed, and
//! the text went into another field. The field is now looked for and
//! tapped in both modes, a miss types nothing, and the mode travels to the
//! runner in the `Input-Dispatch-Mode` header of the request that types.

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient};
use smix_screen::Rect;

use super::a_fill_whose_field_is_absent_types_nothing::{
    Runner, asked, assert_a_miss, base, count, node, text,
};
use crate::plain_runner::Answer;

/// A runner whose screen holds a text field labelled "Password", under a
/// heading "E-mail", and which answers a tap and a typing request.
fn android_runner() -> Runner {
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
    let tree = node(
        None,
        "application",
        rect(0.0, 0.0, 390.0, 844.0),
        vec![heading, field],
    );
    let paths = [
        (
            "/tree",
            Answer::new("200 OK", serde_json::to_string(&tree).expect("a tree")),
        ),
        (
            "/display",
            Answer::new(
                "200 OK",
                r#"{"width":390,"height":844,"pixelsPerPoint":1.0}"#,
            ),
        ),
        (
            "/tap-at-norm-coord",
            Answer::new("200 OK", r#"{"ok":true}"#),
        ),
        (
            "/input-text",
            Answer::new("200 OK", r#"{"ok":true,"status":"ok"}"#),
        ),
    ];
    crate::plain_runner::runner(&paths, Answer::new("404 Not Found", ""))
}

fn android(runner: &Runner, key_events: bool) -> AndroidDriver {
    let mut d = AndroidDriver::new(HttpRunnerClient::with_base(base(runner)));
    d.set_force_key_events(key_events);
    d
}

#[tokio::test]
async fn a_key_events_fill_taps_the_named_field_then_types_carrying_the_mode() {
    let server = android_runner();
    android(&server, true)
        .fill(
            &text("Password"),
            "secret",
            &smix_driver::TypedAsk::default(),
            None,
            false,
        )
        .await
        .expect("the field is on screen");
    let asked = asked(&server);
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 1, "{asked:?}");
    assert_eq!(count(&asked, "/input-text"), 1, "{asked:?}");
    let tap_at = asked.iter().position(|(p, _)| p == "/tap-at-norm-coord");
    let typed_at = asked
        .iter()
        .position(|(p, _)| p == "/input-text")
        .expect("typed");
    assert!(tap_at < Some(typed_at), "typed before the field was tapped");
    assert!(
        asked[typed_at].1.get("focusRect").is_some(),
        "the typing did not name the field it was for: {:?}",
        asked[typed_at].1
    );
    let modes = server.1.modes();
    assert_eq!(modes[typed_at].as_deref(), Some("key-events"), "{modes:?}");
}

#[tokio::test]
async fn a_fill_without_the_flag_carries_no_mode() {
    let server = android_runner();
    android(&server, false)
        .fill(
            &text("Password"),
            "secret",
            &smix_driver::TypedAsk::default(),
            None,
            false,
        )
        .await
        .expect("the field is on screen");
    let asked = asked(&server);
    let typed_at = asked
        .iter()
        .position(|(p, _)| p == "/input-text")
        .expect("typed");
    let modes = server.1.modes();
    assert_eq!(modes[typed_at], None, "{modes:?}");
}

#[tokio::test(start_paused = true)]
async fn a_key_events_fill_of_an_absent_field_fails_and_sends_nothing_to_type() {
    crate::time_runs_faster::time_runs_faster();
    let server = android_runner();
    let began = tokio::time::Instant::now();
    let f = android(&server, true)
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
    assert_eq!(count(&asked, "/clear-text"), 0, "{asked:?}");
    assert_eq!(count(&asked, "/tap-at-norm-coord"), 0, "{asked:?}");
    assert!(
        count(&asked, "/tree") >= 1,
        "the field was never looked for"
    );
}
