//! `stopApp` and `killApp` whose stop the device did not read back pass
//! and say so: a stop that was not read is `verified: false`, not a
//! failure. A stop that was read and did not happen fails in the SDK and
//! never reaches here as a note.

use crate::silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunStepReport, parse_flow_file};

const NOT_READ: &str = "stopping com.t.p: the runner was asked to end the app and gave no state for it, so the stop was not read back";

async fn run(steps: &str, stop_not_read: Option<String>) -> smix_adapter_maestro::RunReport {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("flow.yaml");
    std::fs::write(&path, format!("appId: com.t.p\n---\n{steps}")).expect("write flow");
    let flow = parse_flow_file(&path).expect("the flow parses");
    let app = SilentMockApp {
        stop_not_read,
        ..SilentMockApp::default()
    };
    let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    Adapter::new(&app, base)
        .run(&flow)
        .await
        .expect("the flow passes")
}

#[tokio::test]
async fn a_stop_not_read_back_passes_and_is_said() {
    for steps in ["- launchApp\n- stopApp\n", "- killApp: com.t.p\n"] {
        let report = run(steps, Some(NOT_READ.into())).await;
        let last = report.steps.last().expect("a step ran");
        assert!(matches!(last, RunStepReport::Ok), "{steps}: {last:?}");
        let said: Vec<_> = report
            .warnings
            .iter()
            .filter(|w| w.contains("not read back"))
            .collect();
        assert_eq!(said, [NOT_READ], "{steps}: {:?}", report.warnings);
    }
}

#[tokio::test]
async fn a_stop_read_back_says_nothing() {
    for steps in ["- launchApp\n- stopApp\n", "- killApp: com.t.p\n"] {
        let report = run(steps, None).await;
        assert!(
            !report.warnings.iter().any(|w| w.contains("not read back")),
            "{steps}: {:?}",
            report.warnings
        );
    }
}
