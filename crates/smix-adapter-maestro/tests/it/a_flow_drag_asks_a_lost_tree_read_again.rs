//! A flow's drag on iOS reads its ends from a tree that is asked again
//! when one read is lost in transport, as a find's is: a runner that drops
//! one connection while it restarts its listener does not end the drag.

use smix_adapter_maestro::{Adapter, parse_flow_yaml};
use smix_sdk::{App, HttpRunnerClient, SimctlClient, SimctlDriver};

use crate::plain_runner::{Answer, runner};

const DRAG_ROUTE: &str = "/drag-at-norm-coord";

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
async fn one_tree_read_lost_in_transport_does_not_end_a_flow_drag() {
    let (port, asked) = runner(
        &[
            (
                "/tree",
                Answer::new("200 OK", tree_with_email()).cut_short(),
            ),
            ("/tree", Answer::new("200 OK", tree_with_email())),
            (DRAG_ROUTE, Answer::new("200 OK", r#"{"ok":true}"#)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let app = App::new(SimctlDriver::new(client), SimctlClient::new());
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- drag: { from: { text: Email }, to: \"50%,8%\" }\n")
            .expect("the step parses");
    let base = tempfile::tempdir().expect("a base directory");
    let ran = Adapter::new(&app, base.path().to_path_buf())
        .run(&flow)
        .await;
    assert!(ran.is_ok(), "the second read answers: {ran:?}");
    let paths: Vec<String> = asked
        .lock()
        .expect("log")
        .iter()
        .map(|(p, _)| p.clone())
        // each tree read also asks `/probe/tree`, which this runner lacks
        .filter(|p| p != "/probe/tree")
        .collect();
    assert_eq!(
        paths,
        ["/tree", "/tree", DRAG_ROUTE],
        "the lost read, the whole one, then the drag"
    );
}
