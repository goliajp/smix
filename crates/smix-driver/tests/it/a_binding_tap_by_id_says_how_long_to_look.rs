//! The binding's tap by id tells the runner how long to look for the
//! element, the bound the SDK it serves gave it.

use std::time::Duration;

use smix_driver::binding::BindingDriver;

use crate::plain_runner::{Answer, runner};

#[tokio::test]
async fn a_binding_tap_by_id_sends_its_bound() {
    let (port, asked) = runner(
        &[("/tap-by-id", Answer::new("200 OK", r#"{"ok":true}"#))],
        Answer::new("404 Not Found", ""),
    );
    let tapped = BindingDriver::new(port)
        .tap_by_id("save", Duration::from_millis(750))
        .await
        .expect("answered");
    assert!(tapped);
    let asked = asked.lock().expect("log").clone();
    assert_eq!(
        asked,
        [(
            "/tap-by-id".to_string(),
            serde_json::json!({"id": "save", "lookBoundMs": 750})
        )]
    );
}
