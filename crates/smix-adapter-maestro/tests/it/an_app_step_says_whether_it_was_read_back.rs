//! `launchApp`, `stopApp` and `killApp` read back what they did: a read that
//! differs fails the step with the cause the read carries and the value it
//! read; one that could not be read passes with `verified: false`, its
//! reason and no value; one read as done passes with `verified: true`.
//!
//! The steps that clear the app (`clearState`, `clearKeychain`) launch it
//! afresh and make no read of their own beside the one fresh launch.

use crate::silent_app::SilentMockApp;
use serde_json::{Value, json};
use smix_adapter_maestro::{Adapter, RunError, RunStepReport, parse_flow_file};
use smix_driver::looked::Unverified;
use smix_runner_wire::ReadValue;
use smix_sdk::{Cause, FailureCode};

struct Ran {
    result: Result<smix_adapter_maestro::RunReport, RunError>,
    /// The last step's entry in the run's JSON.
    entry: Value,
    lifecycle: Vec<String>,
}

async fn run(steps: &str, app: SilentMockApp) -> Ran {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("flow.yaml");
    std::fs::write(&path, format!("appId: com.t.p\n---\n{steps}")).expect("write flow");
    let flow = parse_flow_file(&path).expect("the flow parses");
    let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut adapter = Adapter::new(&app, base);
    let result = adapter.run(&flow).await;
    let entry = adapter.step_timings().last().expect("a step ran").to_json();
    let lifecycle = app.lifecycle.lock().unwrap().clone();
    Ran {
        result,
        entry,
        lifecycle,
    }
}

fn launch_reads(read: Unverified) -> SilentMockApp {
    SilentMockApp {
        launch_read: Some(read),
        ..SilentMockApp::default()
    }
}

fn stop_reads(read: Unverified) -> SilentMockApp {
    SilentMockApp {
        stop_read: Some(read),
        ..SilentMockApp::default()
    }
}

fn not_in_front(cause: Cause) -> Unverified {
    Unverified::differs(
        cause,
        ReadValue::of(json!({ "resumed": "com.other" })),
        "com.other is resumed in front",
    )
}

/// The failure of a run that ran `steps` and failed in its last one.
async fn failed(steps: &str, app: SilentMockApp) -> (smix_sdk::ExpectationFailure, Value) {
    let ran = run(steps, app).await;
    match ran.result {
        Err(RunError::Sdk(failure)) => (failure, ran.entry),
        other => panic!("{steps}: the read differs and the step did not fail: {other:?}"),
    }
}

/// The entry of the last step of a run that passed.
async fn passed(steps: &str, app: SilentMockApp) -> (Value, RunStepReport) {
    let ran = run(steps, app).await;
    let mut report = ran
        .result
        .unwrap_or_else(|e| panic!("{steps}: the step failed: {e}"));
    (ran.entry, report.steps.pop().expect("a step ran"))
}

fn says_it_differs(
    steps: &str,
    failure: &smix_sdk::ExpectationFailure,
    entry: &Value,
    cause: &str,
) {
    assert_eq!(
        failure.code,
        FailureCode::AssertionFailed,
        "{steps}: {failure:?}"
    );
    assert_eq!(failure.cause.as_str(), cause, "{steps}: {failure:?}");
    assert_eq!(
        failure.read,
        Some(ReadValue::of(json!({ "resumed": "com.other" }))),
        "{steps}: {failure:?}"
    );
    assert_eq!(entry["verdict"], "failed", "{steps}: {entry}");
    assert_eq!(entry["readOutcome"], "differs", "{steps}: {entry}");
    assert_eq!(
        entry["read"],
        json!({ "resumed": "com.other" }),
        "{steps}: {entry}"
    );
    assert_eq!(entry["cause"], cause, "{steps}: {entry}");
    assert_eq!(
        entry["why"], "com.other is resumed in front",
        "{steps}: {entry}"
    );
}

fn says_it_was_not_read(steps: &str, entry: &Value, report: &RunStepReport) {
    assert!(
        matches!(report, RunStepReport::Read(_)),
        "{steps}: {report:?}"
    );
    assert_eq!(entry["verdict"], "ok", "{steps}: {entry}");
    assert_eq!(entry["verified"], false, "{steps}: {entry}");
    assert_eq!(entry["readOutcome"], "unread", "{steps}: {entry}");
    assert_eq!(entry["why"], "the front was not read", "{steps}: {entry}");
    assert!(entry.get("read").is_none(), "{steps}: {entry}");
    assert!(entry.get("cause").is_none(), "{steps}: {entry}");
}

#[tokio::test]
async fn a_launch_read_otherwise_fails_with_the_cause_it_carries() {
    let mut walked = 0;
    for steps in ["- launchApp\n", "- launchApp: { stopApp: false }\n"] {
        for (cause, said) in [(Cause::Device, "device"), (Cause::App, "app")] {
            let (failure, entry) = failed(steps, launch_reads(not_in_front(cause))).await;
            says_it_differs(steps, &failure, &entry, said);
            assert!(
                failure
                    .message
                    .contains("launchApp com.t.p: com.other is resumed in front"),
                "{steps}: {}",
                failure.message
            );
            walked += 1;
        }
    }
    assert_eq!(walked, 4);
}

#[tokio::test]
async fn a_launch_not_read_passes_and_says_so() {
    for steps in ["- launchApp\n", "- launchApp: { stopApp: false }\n"] {
        let not_read = launch_reads(Unverified::unread("the front was not read"));
        let (entry, report) = passed(steps, not_read).await;
        says_it_was_not_read(steps, &entry, &report);
    }
}

#[tokio::test]
async fn a_launch_read_in_front_passes_and_is_verified() {
    for steps in ["- launchApp\n", "- launchApp: { stopApp: false }\n"] {
        let (entry, report) = passed(steps, SilentMockApp::default()).await;
        assert!(
            matches!(&report, RunStepReport::Read(read) if read.not_verified.is_none()),
            "{steps}: {report:?}"
        );
        assert_eq!(entry["verified"], true, "{steps}: {entry}");
        assert_eq!(entry["readOutcome"], "matched", "{steps}: {entry}");
        assert!(entry["why"].is_null(), "{steps}: {entry}");
    }
}

#[tokio::test]
async fn a_stop_read_still_running_fails() {
    let mut walked = 0;
    for steps in ["- stopApp\n", "- killApp\n", "- killApp: com.t.p\n"] {
        let (failure, entry) = failed(steps, stop_reads(not_in_front(Cause::Device))).await;
        says_it_differs(steps, &failure, &entry, "device");
        walked += 1;
    }
    assert_eq!(walked, 3);
}

#[tokio::test]
async fn a_stop_not_read_passes_and_says_so() {
    for steps in ["- stopApp\n", "- killApp\n"] {
        let not_read = stop_reads(Unverified::unread("the front was not read"));
        let (entry, report) = passed(steps, not_read).await;
        says_it_was_not_read(steps, &entry, &report);
    }
}

/// The app named in front is the one asked about, with the flow's app
/// launched and with `stopApp: false`.
#[tokio::test]
async fn the_app_named_in_front_is_the_one_read() {
    let ran = run(
        "- launchApp: { front: com.y }\n- launchApp: { stopApp: false, front: com.y }\n\
         - launchApp: { stopApp: false }\n",
        SilentMockApp::default(),
    )
    .await;
    ran.result.expect("the steps pass");
    assert_eq!(
        ran.lifecycle,
        [
            "launch com.t.p front com.y state false keychain false",
            "foreground com.t.p front com.y",
            "foreground com.t.p front com.t.p",
        ]
    );
}

/// `clearState` and `clearKeychain` launch afresh once and read nothing of
/// their own; a launch that clears makes its one launch read.
#[tokio::test]
async fn a_step_that_clears_the_app_makes_its_reads_once() {
    for (steps, want) in [
        (
            "- clearState\n",
            "launch fresh com.t.p state true keychain false",
        ),
        (
            "- clearKeychain\n",
            "launch fresh com.t.p state false keychain true",
        ),
        (
            "- launchApp: { clearState: true }\n",
            "launch com.t.p front com.t.p state true keychain false",
        ),
        (
            "- launchApp: { clearKeychain: true }\n",
            "launch com.t.p front com.t.p state false keychain true",
        ),
    ] {
        let ran = run(steps, SilentMockApp::default()).await;
        ran.result.expect("the step passes");
        assert_eq!(ran.lifecycle, [want], "{steps}");
    }
}
