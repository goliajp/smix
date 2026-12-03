//! A `notVisible` wait for an element that is not there passes at once,
//! and the run says it waited for nothing; a step's warnings are said as
//! the step ends, so a run that fails later still shows them.

use std::sync::{Arc, Mutex};

use crate::silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunStepReport, parse_flow_file};

fn flow(yaml: &str) -> smix_adapter_maestro::Flow {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("flow.yaml");
    std::fs::write(&path, yaml).expect("write flow");
    parse_flow_file(&path).expect("the flow parses")
}

fn base() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

const WAIT_GONE: &str = "appId: com.t.p\n---\n- extendedWaitUntil:\n    notVisible:\n      id: never-there\n    timeout: 5000\n";

#[tokio::test]
async fn a_wait_for_what_is_there_looks_and_then_waits() {
    let app = SilentMockApp {
        on_screen: vec![r#"{ id="never-there" }"#.into()],
        ..SilentMockApp::default()
    };
    let report = Adapter::new(&app, base())
        .run(&flow(WAIT_GONE))
        .await
        .expect("the wait passes");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let calls = app.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        [
            r#"find { id="never-there" }"#,
            r#"wait_for_not_visible { id="never-there" }"#
        ],
        "expected a look, then the wait"
    );
}

#[tokio::test]
async fn a_wait_for_what_is_not_there_says_it_waited_for_nothing() {
    let app = SilentMockApp::default();
    let report = Adapter::new(&app, base())
        .run(&flow(WAIT_GONE))
        .await
        .expect("the wait passes");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls.lock().unwrap().clone();
    assert!(
        !calls.iter().any(|c| c.starts_with("wait_for_not_visible")),
        "nothing to wait for, and it waited: {calls:?}"
    );
    assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    let said = &report.warnings[0];
    assert!(said.contains("never-there"), "{said}");
    assert!(said.contains("waited for nothing"), "{said}");
}

#[tokio::test]
async fn a_warning_is_said_before_a_later_step_fails() {
    let app = SilentMockApp {
        asserts_fail: true,
        ..SilentMockApp::default()
    };
    let said: Arc<Mutex<Vec<String>>> = Arc::default();
    let heard = Arc::clone(&said);
    let yaml = format!("{WAIT_GONE}- assertVisible:\n    id: also-never-there\n");
    let ran = Adapter::new(&app, base())
        .with_warn(move |w| heard.lock().unwrap().push(w.to_string()))
        .run(&flow(&yaml))
        .await;
    assert!(ran.is_err(), "the second step should fail");
    let said = said.lock().unwrap().clone();
    assert_eq!(
        said.len(),
        1,
        "expected step 1's warning said before step 2 failed, got {said:?}"
    );
    assert!(said[0].contains("waited for nothing"), "{}", said[0]);
}
