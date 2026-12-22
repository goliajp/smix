//! A field that was tapped and took no keyboard focus is named.
//!
//! A fill of a field named by id taps it and then types into whatever
//! holds focus. When nothing did, the caller read
//!
//!     ELEMENT_NOT_FOUND: runner /fill returned status 404:
//!     {"ok":false,"error":"not_found","selector":{"text":"_focused_"}}
//!
//! — a selector they never wrote, for an element that was found and
//! tapped. What happened is that the tap landed and focus did not follow
//! in the time the runner looked for it.

use crate::plain_runner::{Answer, Asked};
use smix_driver::{HttpRunnerClient, SimctlDriver};
use smix_error::FailureCode;
use smix_screen::{A11yNode, Rect};
use smix_selector::{Modifiers, Selector};

const SAW: &str = "nothing took keyboard focus and no keyboard came up in 14 looks over 2.1 s";

fn node(raw_type: &str, identifier: Option<&str>, bounds: Rect) -> A11yNode {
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
        raw_type: raw_type.into(),
        element_type_raw: 1,
        role: None,
        identifier: identifier.map(String::from),
        label: None,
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
        children: vec![],
    }
}

fn screen() -> A11yNode {
    let mut root = node(
        "application",
        None,
        Rect {
            x: 0.0,
            y: 0.0,
            w: 390.0,
            h: 844.0,
        },
    );
    root.children = vec![node(
        "textField",
        Some("fixture-input"),
        Rect {
            x: 50.0,
            y: 100.0,
            w: 200.0,
            h: 40.0,
        },
    )];
    root
}

fn field() -> Selector {
    Selector::Id {
        id: "fixture-input".into(),
        modifiers: Modifiers::default(),
    }
}

/// A driver on a runner whose tap lands on the field and whose `/fill`
/// answers `fill`, and what the runner was asked.
fn on_a_runner(fill: Answer) -> (SimctlDriver, Asked) {
    let tapped = serde_json::json!({
        "ok": true,
        "chain": [{
            "identifier": "fixture-input",
            "label": "",
            "frame": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0}
        }]
    });
    let tree = serde_json::to_string(&screen()).expect("a tree");
    let (port, asked) = crate::plain_runner::runner(
        &[
            ("/tree", Answer::new("200 OK", tree)),
            (
                "/tap-at-norm-coord",
                Answer::new("200 OK", tapped.to_string()),
            ),
            ("/fill", fill),
        ],
        Answer::new("404 Not Found", ""),
    );
    let driver = SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )));
    (driver, asked)
}

/// The field was tapped once and the fill was sent once.
fn tapped_and_filled_once(asked: &Asked) {
    let paths: Vec<String> = asked
        .lock()
        .expect("the request log")
        .iter()
        .map(|(path, _)| path.clone())
        .collect();
    for path in ["/tap-at-norm-coord", "/fill"] {
        assert_eq!(
            paths.iter().filter(|p| p.as_str() == path).count(),
            1,
            "{path} in {paths:?}"
        );
    }
}

fn not_found(saw: Option<&str>) -> Answer {
    let mut body = serde_json::json!({
        "ok": false, "error": "not_found", "selector": {"text": "_focused_"}
    });
    if let Some(saw) = saw {
        body["saw"] = saw.into();
    }
    Answer::new("404 Not Found", body.to_string())
}

#[tokio::test]
async fn the_failure_names_the_field_and_what_the_runner_saw() {
    let (d, asked) = on_a_runner(not_found(Some(SAW)));
    let f = d
        .fill(
            &field(),
            "hello",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect_err("nothing took focus");
    tapped_and_filled_once(&asked);
    assert_eq!(f.code, FailureCode::ElementNotFound);
    // found and tapped, so not the flow's; which of the hint's readings holds was not read
    assert_eq!(f.cause, smix_error::Cause::Unknown);
    assert_eq!(
        f.message,
        format!(
            "{} was tapped and did not take keyboard focus, so nothing was typed: {SAW}",
            smix_selector::describe_selector(&field())
        )
    );
    assert_eq!(f.selector, Some(field()));
    let hint = f.hint.as_deref().unwrap_or_default();
    assert!(
        hint.contains("use `with_force_key_events(true)`: "),
        "{hint}"
    );
    assert_eq!(hint.matches("--").count(), 0, "{hint}");
    // what was on screen when it was given up on, read after the refusal
    let seen: Vec<_> = f
        .visible_elements
        .iter()
        .filter_map(|e| e.id.as_deref())
        .collect();
    assert_eq!(seen, ["fixture-input"], "{:?}", f.visible_elements);
    assert!(f.message.contains("id=\"fixture-input\""), "{}", f.message);
}

#[tokio::test]
async fn a_runner_that_says_nothing_of_what_it_saw_is_still_put_in_the_callers_words() {
    let (d, asked) = on_a_runner(not_found(None));
    let f = d
        .fill(
            &field(),
            "hello",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect_err("nothing took focus");
    tapped_and_filled_once(&asked);
    assert_eq!(f.code, FailureCode::ElementNotFound);
    assert_eq!(
        f.message,
        format!(
            "{} was tapped and did not take keyboard focus, so nothing was typed: the \
             runner found no element holding focus and no keyboard",
            smix_selector::describe_selector(&field())
        )
    );
}

#[tokio::test]
async fn any_other_answer_to_the_fill_is_left_as_it_was() {
    let (d, asked) = on_a_runner(Answer::new(
        "500 Internal Server Error",
        r#"{"error":"boom"}"#,
    ));
    let f = d
        .fill(
            &field(),
            "hello",
            &smix_driver::TypedAsk::default(),
            None,
            true,
        )
        .await
        .expect_err("the runner failed");
    tapped_and_filled_once(&asked);
    assert_eq!(f.code, FailureCode::DriverError);
    assert!(f.message.contains("500"), "{}", f.message);
    assert!(
        !f.message.contains("keyboard focus"),
        "a runner that broke said nothing about focus: {}",
        f.message
    );
}
