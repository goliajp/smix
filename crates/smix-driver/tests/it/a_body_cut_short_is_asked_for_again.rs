//! A 404 whose body stops before the length it declared was not read. It
//! is not the empty 404 of a runner without the route: the tap, the read
//! of the tree and the look are each made again, and nobody asks `/health`
//! what the runner is.

use std::time::Duration;

use smix_driver::{HttpRunnerClient, SimctlDriver, TapMode};
use smix_selector::{Modifiers, Pattern, Selector};

use crate::plain_runner::{Answer, Asked, runner};

const NOT_FOUND: &str = r#"{"ok":false,"error":"not_found"}"#;

fn ios(port: u16) -> SimctlDriver {
    SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
}

fn email() -> Selector {
    Selector::Text {
        text: Pattern::text("Email"),
        modifiers: Modifiers::default(),
    }
}

fn cut_404() -> Answer {
    Answer::new("404 Not Found", NOT_FOUND).cut_short()
}

/// An app showing one label, `Email`.
fn tree_with_email() -> Answer {
    let email = serde_json::json!({
        "rawType": "staticText", "label": "Email", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 20.0, "y": 100.0, "w": 200.0, "h": 40.0}, "children": []
    });
    let app = serde_json::json!({
        "rawType": "application", "label": null, "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0}, "children": [email]
    });
    Answer::new("200 OK", app.to_string())
}

fn times(asked: &Asked, path: &str) -> usize {
    let asked = asked.lock().expect("log");
    asked.iter().filter(|(p, _)| p == path).count()
}

#[tokio::test]
async fn a_tap_by_selector_whose_404_was_cut_short_is_sent_again() {
    let (port, asked) = runner(
        &[
            ("/tap", cut_404()),
            ("/tap", Answer::new("200 OK", r#"{"matchedLabel":"Email"}"#)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let tapped = ios(port)
        .tap_with_mode(
            &email(),
            TapMode::DaemonProxySynthesize,
            None,
            smix_driver::TargetLook::usual(),
        )
        .await;
    assert!(tapped.is_ok(), "the tap was not made again: {tapped:?}");
    assert_eq!(times(&asked, "/tap"), 2, "the cut answer, then the whole");
    assert_eq!(times(&asked, "/health"), 0);
}

#[tokio::test]
async fn a_wait_whose_tree_404_was_cut_short_reads_the_tree_again() {
    let (port, asked) = runner(
        &[
            ("/tree", cut_404()),
            ("/tree", tree_with_email()),
            ("/find", Answer::new("200 OK", r#"{"found":true}"#)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let seen = ios(port)
        .wait_for(&email(), Duration::from_secs(5), None)
        .await;
    assert!(seen.is_ok(), "the tree was not read again: {seen:?}");
    assert_eq!(times(&asked, "/tree"), 2, "the cut answer, then the whole");
    assert_eq!(times(&asked, "/health"), 0);
}

#[tokio::test]
async fn a_look_whose_find_404_was_cut_short_looks_again() {
    let (port, asked) = runner(
        &[
            ("/find", cut_404()),
            ("/find", Answer::new("200 OK", r#"{"found":true}"#)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let found = ios(port).find(&email(), None).await;
    assert!(
        matches!(found, Ok(true)),
        "the look was not made again: {found:?}"
    );
    assert_eq!(times(&asked, "/find"), 2, "the cut answer, then the whole");
    assert_eq!(times(&asked, "/health"), 0);
}
