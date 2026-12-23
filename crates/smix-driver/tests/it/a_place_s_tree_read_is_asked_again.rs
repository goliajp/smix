//! On iOS the tree a gesture's place is read from is asked again when one
//! read fails in transport, as every tree read of a find is: a runner
//! that drops one connection while it restarts its listener does not end
//! a drag, a swipe from an element or an anchored tap.

use std::time::Duration;

use smix_driver::{HttpRunnerClient, SimctlDriver};
use smix_selector::{Modifiers, Pattern, Selector};

use crate::plain_runner::{Answer, runner};

/// An app 400 by 800 showing one label, `Email`, at x 20..220, y 100..140.
fn tree_with_email() -> String {
    let email = serde_json::json!({
        "rawType": "staticText", "label": "Email", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 20.0, "y": 100.0, "w": 200.0, "h": 40.0}, "children": []
    });
    serde_json::json!({
        "rawType": "application", "label": null, "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0}, "children": [email]
    })
    .to_string()
}

#[tokio::test]
async fn one_tree_read_lost_in_transport_does_not_end_the_looking() {
    let (port, asked) = runner(
        &[
            (
                "/tree",
                Answer::new("200 OK", tree_with_email()).cut_short(),
            ),
            ("/tree", Answer::new("200 OK", tree_with_email())),
        ],
        Answer::new("404 Not Found", ""),
    );
    let ios = SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )));
    let email = Selector::Text {
        text: Pattern::text("Email"),
        modifiers: Modifiers::default(),
    };
    // one pass: what reads the tree twice is the transport retry, not the looking
    let at = smix_driver::locate_for(&ios, &email, Duration::ZERO).await;
    let (nx, ny) = at.expect("the second read answers");
    assert!(
        (nx - 0.3).abs() < 1e-9 && (ny - 0.15).abs() < 1e-9,
        "{nx} {ny}"
    );
    let trees = asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(p, _)| p == "/tree")
        .count();
    assert_eq!(trees, 2, "the lost read, then the whole one");
}
