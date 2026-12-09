//! Each setting of a `setEnvironment` step says whether what it set was
//! read back, in the step's own entry of the run's JSON.
//!
//! On an iOS simulator a language and a time zone are handed to the app
//! when it launches; nothing on the simulator holds them afterwards, so
//! the step passes and says they were not read back. Named after the app
//! has launched they are refused, and the refusal names the command that
//! sets the whole simulator where there is one.

use crate::silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunError, parse_flow_file};

const SIM: &str = "A6E0D8D5-E9AA-43CD-BBFE-0F7CBC7F4150";

fn flow(steps: &str) -> smix_adapter_maestro::Flow {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("flow.yaml");
    std::fs::write(&path, format!("appId: com.t.p\n---\n{steps}")).expect("write flow");
    parse_flow_file(&path).expect("the flow parses")
}

fn base() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[tokio::test]
async fn a_launch_argument_is_said_not_to_be_read_back() {
    let app = SilentMockApp::default();
    let mut adapter = Adapter::new(&app, base()).with_device_id(SIM);
    adapter
        .run(&flow(
            "- setEnvironment:\n    locale: ja-JP\n    timeZone: Asia/Tokyo\n- back\n",
        ))
        .await
        .expect("both steps pass");
    let steps = adapter.step_timings();
    assert_eq!(steps.len(), 2);
    let step = steps[0].to_json();
    let Some(read) = step["readBack"].as_array() else {
        panic!("the setEnvironment step's entry has no readBack: {step}");
    };
    assert_eq!(read.len(), 2, "one entry for each setting named: {step}");
    for (entry, setting) in read.iter().zip(["locale", "timeZone"]) {
        assert_eq!(entry["setting"], setting, "{entry}");
        assert_eq!(entry["verified"], false, "{entry}");
        let why = entry["why"]
            .as_str()
            .expect("an unverified setting says why");
        assert!(
            why.contains("a launch argument cannot be read back"),
            "{setting}: {why}"
        );
        assert!(why.contains(setting), "{why}");
        // a simulator has a language of its own, which the command line
        // sets: the reason is where this value went, not what the device lacks
        assert!(
            !why.contains("keeps no"),
            "{setting}: the reason says the simulator lacks what `smix sim settings` sets: {why}"
        );
        assert!(
            why.contains("written nowhere on the simulator"),
            "{setting}: {why}"
        );
    }
    let other = steps[1].to_json();
    assert!(
        other.get("readBack").is_none(),
        "a step that set nothing has a readBack: {other}"
    );
}

async fn refusal_after_launch(setting: &str) -> String {
    let app = SilentMockApp::default();
    let mut adapter = Adapter::new(&app, base()).with_device_id(SIM);
    let ran = adapter
        .run(&flow(&format!(
            "- launchApp\n- setEnvironment:\n    {setting}\n"
        )))
        .await;
    match ran {
        Err(RunError::Sdk(f)) => f.message,
        other => panic!("`{setting}` after launchApp was not refused: {other:?}"),
    }
}

#[tokio::test]
async fn a_language_named_after_launch_is_refused_with_the_command_for_the_whole_simulator() {
    let cases = [
        ("ja-JP", "language=ja region=JP"),
        ("zh-Hans-CN", "language=zh-Hans region=CN"),
        ("fr", "language=fr"),
    ];
    for (tag, settings) in cases {
        let said = refusal_after_launch(&format!("locale: {tag}")).await;
        assert!(
            said.contains("put setEnvironment before launchApp"),
            "{said}"
        );
        let command = format!("`smix sim settings --device {SIM} {settings}`");
        assert!(said.contains(&command), "{tag}: no {command} in: {said}");
    }
}

#[tokio::test]
async fn a_time_zone_named_after_launch_is_refused_without_a_command_that_would_refuse() {
    let said = refusal_after_launch("timeZone: Asia/Tokyo").await;
    assert!(
        said.contains("put setEnvironment before launchApp"),
        "{said}"
    );
    assert!(
        said.contains("`smix sim settings` sets no time zone on a simulator"),
        "{said}"
    );
    assert!(!said.contains("time-zone="), "{said}");
}
