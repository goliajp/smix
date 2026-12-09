//! On iOS a match in the tree is confirmed by asking the runner whether an
//! element with that label is on screen now. For a label over several
//! lines the question carries the label whole, line breaks included, and
//! the wait's verdict is the runner's answer to it: found, whichever form
//! the selector had; not on screen, when the runner says so.

use std::time::Duration;

use smix_driver::{HttpRunnerClient, SimctlDriver};
use smix_error::FailureCode;
use smix_selector::{Modifiers, Pattern, Selector};

use crate::plain_runner::{Answer, Asked, runner};

const THREE_LINES: &str = "Clockwise: In (+1)\nCounter-clockwise: Out (-1)\nTrigger point: Feet";

fn ios(port: u16) -> SimctlDriver {
    SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
}

/// An app showing one static text with the three-line label and no
/// identifier.
fn tree() -> Answer {
    let node = |raw: &str, label: Option<&str>, bounds: [f64; 4], children: serde_json::Value| {
        serde_json::json!({
            "rawType": raw, "label": label, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": bounds[0], "y": bounds[1], "w": bounds[2], "h": bounds[3]},
            "children": children
        })
    };
    let lines = node(
        "staticText",
        Some(THREE_LINES),
        [20.0, 100.0, 300.0, 66.0],
        serde_json::json!([]),
    );
    let app = node(
        "application",
        None,
        [0.0, 0.0, 400.0, 800.0],
        serde_json::json!([lines]),
    );
    Answer::new("200 OK", app.to_string())
}

fn forms() -> Vec<Selector> {
    let text = |text: Pattern| Selector::Text {
        text,
        modifiers: Modifiers::default(),
    };
    vec![
        text(Pattern::text(THREE_LINES)),
        text(Pattern::regex("Clockwise.*")),
        text(Pattern::regex("(?s)^Clockwise.*Feet$")),
        Selector::Label {
            label: THREE_LINES.into(),
            modifiers: Modifiers::default(),
        },
    ]
}

/// The text each `/find` asked about.
fn asked_about(asked: &Asked) -> Vec<String> {
    asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(path, _)| path == "/find")
        .map(|(_, body)| {
            assert_eq!(body["requireOnScreen"], true, "{body}");
            body["selector"]["text"]
                .as_str()
                .unwrap_or_else(|| panic!("no selector.text in {body}"))
                .to_string()
        })
        .collect()
}

#[tokio::test]
async fn every_form_is_found_when_the_runner_confirms_the_label() {
    let all = forms();
    assert_eq!(all.len(), 4);
    for selector in &all {
        let (port, asked) = runner(
            &[("/tree", tree())],
            Answer::new("200 OK", r#"{"ok":true,"found":true}"#),
        );
        let node = ios(port)
            .wait_for(selector, Duration::from_secs(2), None)
            .await
            .unwrap_or_else(|e| panic!("{selector:?}: {}", e.message));
        assert_eq!(node.label.as_deref(), Some(THREE_LINES), "{selector:?}");
        assert_eq!(asked_about(&asked), vec![THREE_LINES], "{selector:?}");
    }
}

#[tokio::test]
async fn a_runner_that_does_not_see_the_label_on_screen_ends_the_wait_as_a_miss() {
    let all = forms();
    assert_eq!(all.len(), 4);
    for selector in &all {
        let (port, asked) = runner(
            &[("/tree", tree())],
            Answer::new("200 OK", r#"{"ok":true,"found":false}"#),
        );
        let failure = ios(port)
            .wait_for(selector, Duration::from_millis(700), None)
            .await
            .expect_err("the runner never confirms it");
        assert_eq!(failure.code, FailureCode::Timeout, "{selector:?}");
        let hint = failure.hint.as_deref().expect("a hint");
        assert!(
            hint.contains("the a11y tree matched this selector"),
            "{selector:?}: {hint}"
        );
        let about = asked_about(&asked);
        assert!(!about.is_empty(), "{selector:?}: never asked");
        assert!(about.iter().all(|t| t == THREE_LINES), "{about:?}");
    }
}

#[tokio::test]
async fn a_literal_asked_whether_it_is_there_goes_to_the_runner_whole() {
    let (port, asked) = runner(
        &[("/tree", tree())],
        Answer::new("200 OK", r#"{"ok":true,"found":false}"#),
    );
    let there = ios(port)
        .find(&forms()[0], None)
        .await
        .expect("the runner answered");
    assert!(!there);
    assert_eq!(asked_about(&asked), vec![THREE_LINES]);
    let trees = asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(path, _)| path == "/tree")
        .count();
    assert_eq!(
        trees, 0,
        "a literal is asked of the runner, not read from the tree"
    );
}
