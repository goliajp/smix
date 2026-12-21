//! `stopApp` and `killApp` whose stop the device did not read back pass
//! and say so: a stop that was not read is `verified: false` with its
//! reason in the step's entry, not a failure. A stop read back as done says
//! `verified: true` and leaves no warning.

use crate::silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunStepReport, StepTiming, parse_flow_file};
use smix_driver::looked::Unverified;

const NOT_READ: &str =
    "the runner was asked to end the app and gave no state for it, so the stop was not read back";

async fn run(
    steps: &str,
    stop_read: Option<Unverified>,
) -> (RunStepReport, StepTiming, Vec<String>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("flow.yaml");
    std::fs::write(&path, format!("appId: com.t.p\n---\n{steps}")).expect("write flow");
    let flow = parse_flow_file(&path).expect("the flow parses");
    let app = SilentMockApp {
        stop_read,
        ..SilentMockApp::default()
    };
    let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut adapter = Adapter::new(&app, base);
    let mut report = adapter.run(&flow).await.expect("the flow passes");
    let timing = adapter.step_timings().last().expect("a step ran").clone();
    let last = report.steps.pop().expect("a step ran");
    (last, timing, report.warnings)
}

#[tokio::test]
async fn a_stop_not_read_back_passes_and_is_said() {
    for (steps, said) in [
        (
            "- launchApp\n- stopApp\n",
            "stopApp com.t.p: not verified: ",
        ),
        ("- killApp: com.t.p\n", "killApp com.t.p: not verified: "),
    ] {
        let (last, timing, warnings) = run(steps, Some(Unverified::unread(NOT_READ))).await;
        assert!(
            matches!(&last, RunStepReport::Read(read) if read.not_verified.is_some()),
            "{steps}: {last:?}"
        );
        let entry = timing.to_json();
        assert_eq!(entry["verdict"], "ok", "{steps}: {entry}");
        assert_eq!(entry["verified"], false, "{steps}: {entry}");
        assert_eq!(entry["readOutcome"], "unread", "{steps}: {entry}");
        assert_eq!(entry["why"], NOT_READ, "{steps}: {entry}");
        assert!(entry.get("read").is_none(), "{steps}: {entry}");
        assert_eq!(warnings, [format!("{said}{NOT_READ}")], "{steps}");
    }
}

#[tokio::test]
async fn a_stop_read_back_says_nothing() {
    for steps in ["- launchApp\n- stopApp\n", "- killApp: com.t.p\n"] {
        let (_, timing, warnings) = run(steps, None).await;
        let entry = timing.to_json();
        assert_eq!(entry["verified"], true, "{steps}: {entry}");
        assert_eq!(entry["readOutcome"], "matched", "{steps}: {entry}");
        assert!(entry["why"].is_null(), "{steps}: {entry}");
        assert!(warnings.is_empty(), "{steps}: {warnings:?}");
    }
}
