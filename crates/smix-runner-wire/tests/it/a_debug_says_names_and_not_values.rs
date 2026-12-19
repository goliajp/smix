//! `{:?}` of a request or an event that can carry a secret says which
//! keys it has, not what they hold.

use smix_runner_wire::{RecordedEvent, SessionAppLifecycleRequest};

#[test]
fn a_launch_names_its_variables() {
    let said = format!(
        "{:?}",
        SessionAppLifecycleRequest {
            session_id: "s-1".into(),
            args: vec!["--fresh".into()],
            env: [("E2E_PW".to_string(), "hunter2-secret".to_string())].into(),
            wait_for_foreground_ms: Some(150),
            wait_for_interactive_ms: None,
        }
    );
    assert!(!said.contains("hunter2"), "{said}");
    for other in [
        "s-1",
        "--fresh",
        "E2E_PW",
        "Some(150)",
        "wait_for_interactive_ms: None",
    ] {
        assert!(said.contains(other), "{other} is missing: {said}");
    }
}

#[test]
fn a_recorded_event_names_its_fields() {
    let event: RecordedEvent = serde_json::from_value(serde_json::json!({
        "rawCode": 1018, "timestampMs": 12.5, "payloadDescription": "value: hunter2-secret",
    }))
    .expect("an event");
    let said = format!("{event:?}");
    assert!(!said.contains("hunter2"), "{said}");
    for other in ["1018", "12.5", "payloadDescription"] {
        assert!(said.contains(other), "{other} is missing: {said}");
    }
}
