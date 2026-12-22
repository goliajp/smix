//! A step that fails on a read-back says what was read, under the same
//! names, in the three things a run writes: its `--json` line,
//! `run-summary.json` and the step's own record.

use super::*;
use serde_json::{Value, json};
use smix_driver::looked::Unverified;
use smix_runner_wire::{READ, READ_OUTCOME, ReadValue};

#[allow(
    dead_code,
    reason = "the stand-in is shared with a test binary that reads fields this one does not"
)]
#[path = "../../../tests/it/silent_app.rs"]
mod silent_app;

const WHY: &str = "com.other is resumed in front of com.t.p, in a task of its own";

fn differs() -> Unverified {
    Unverified::differs(
        Cause::App,
        ReadValue::of(json!({ "resumed": "com.other" })),
        WHY,
    )
}

/// The fields a surface says of the failed read, by name.
fn said(entry: &Value) -> Value {
    json!({
        "code": entry["code"],
        "cause": entry["cause"],
        READ_OUTCOME: entry[READ_OUTCOME],
        READ: entry[READ],
        "why": entry["why"],
    })
}

/// What a run of `steps` on `adapter` wrote: its `--json` failure line,
/// its `run-summary.json` and the record of its first step, a `verb`.
async fn failed_outputs(
    mut adapter: Adapter<'_, silent_app::SilentMockApp>,
    debug: &Path,
    steps: &str,
    verb: &str,
) -> (Value, Value, Value) {
    let flow = crate::parse_flow_yaml(&format!("appId: com.t.p\n---\n{steps}")).unwrap();
    let failure = adapter.run(&flow).await.expect_err("the read differs");
    assert_eq!(run_error_to_exit(&failure), 3, "{steps}");
    let timing = crate::RunTiming {
        total_ms: 0,
        setup_ms: 0,
        teardown_ms: 0,
        steps: adapter.step_timings().to_vec(),
    };
    let recorded = Recorded {
        steps: adapter.debug_records().to_vec(),
        chains: Vec::new(),
        warnings: Vec::new(),
    };
    let line = json_failure_line(
        Path::new("flow.yaml"),
        &failure,
        adapter.stopped_in_step(),
        &recorded,
        &timing,
    );
    write_debug_output(
        debug,
        Path::new("flow.yaml"),
        &Err(failure),
        &recorded,
        &timing,
    )
    .unwrap();
    let summary = read_json(&debug.join("run-summary.json"));
    let record = read_json(&debug.join(format!("step-1-{verb}.json")));
    (line, summary, record)
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[tokio::test]
async fn a_step_that_read_otherwise_says_what_it_read_in_each_output() {
    let want = json!({
        "code": "ASSERTION_FAILED",
        "cause": "app",
        READ_OUTCOME: "differs",
        READ: { "resumed": "com.other" },
        "why": WHY,
    });
    let mut walked = 0;
    for (steps, verb, app) in [
        (
            "- launchApp\n",
            "launchapp",
            silent_app::SilentMockApp {
                launch_read: Some(differs()),
                ..Default::default()
            },
        ),
        (
            "- launchApp: { stopApp: false }\n",
            "launchapp",
            silent_app::SilentMockApp {
                launch_read: Some(differs()),
                ..Default::default()
            },
        ),
        (
            "- stopApp\n",
            "stopapp",
            silent_app::SilentMockApp {
                stop_read: Some(differs()),
                ..Default::default()
            },
        ),
        (
            "- killApp\n",
            "killapp",
            silent_app::SilentMockApp {
                stop_read: Some(differs()),
                ..Default::default()
            },
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let debug = dir.path().join("debug");
        let adapter = Adapter::new(&app, dir.path().into()).with_debug_output(debug.clone());
        let (line, summary, record) = failed_outputs(adapter, &debug, steps, verb).await;
        for (surface, entry) in [
            ("--json, the failure", &line["failure"]),
            ("--json, the step", &line["timing"]["steps"][0]),
            ("run-summary.json, the step", &summary["timing"]["steps"][0]),
            ("the step's record", &record["outcome"]["failed"]),
        ] {
            assert_eq!(said(entry), want, "{steps}: {surface}: {entry}");
        }
        assert_eq!(line["failure"]["judgesTheScreen"], false, "{steps}: {line}");
        walked += 1;
    }
    assert_eq!(walked, 4);
}

#[tokio::test]
async fn a_step_not_read_back_passes_and_its_record_says_so() {
    const NOT_READ: &str = "the window list could not be read";
    let mut walked = 0;
    for (steps, verb, app) in [
        (
            "- launchApp\n",
            "launchapp",
            silent_app::SilentMockApp {
                launch_read: Some(Unverified::unread(NOT_READ)),
                ..Default::default()
            },
        ),
        (
            "- stopApp\n",
            "stopapp",
            silent_app::SilentMockApp {
                stop_read: Some(Unverified::unread(NOT_READ)),
                ..Default::default()
            },
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let debug = dir.path().join("debug");
        let flow = crate::parse_flow_yaml(&format!("appId: com.t.p\n---\n{steps}")).unwrap();
        let mut adapter = Adapter::new(&app, dir.path().into()).with_debug_output(debug.clone());
        if let Err(e) = adapter.run(&flow).await {
            panic!("{steps}: a step not read back failed the run: {e}");
        }
        let record = read_json(&debug.join(format!("step-1-{verb}.json")));
        assert_eq!(record["outcome"], "ok", "{steps}: {record}");
        assert_eq!(record["verified"], false, "{steps}: {record}");
        assert_eq!(record[READ_OUTCOME], "unread", "{steps}: {record}");
        assert_eq!(record["why"], NOT_READ, "{steps}: {record}");
        assert!(
            record.get(READ).is_none(),
            "{steps}: nothing was read: {record}"
        );
        walked += 1;
    }
    assert_eq!(walked, 2);
}

/// An `adb` over one font scale kept in `dir`, 1.0, that takes no other:
/// setting 1.15 leaves it as it was.
fn a_scale_that_stays(
    dir: &Path,
) -> impl Fn() -> Result<std::process::Command, String> + Send + Sync + 'static {
    let script = dir.join("adb");
    std::fs::write(
        &script,
        "case \"$*\" in\n  *'settings get system font_scale') echo 1.0 ;;\n  \
         *'settings put system font_scale '*) ;;\n  *) exit 64 ;;\nesac\n",
    )
    .unwrap();
    move || {
        let mut c = std::process::Command::new("sh");
        c.arg(&script);
        Ok(c)
    }
}

#[tokio::test]
async fn a_setting_read_otherwise_is_said_with_its_row_in_the_failure() {
    let dir = tempfile::tempdir().unwrap();
    let debug = dir.path().join("debug");
    let app = silent_app::SilentMockApp::default();
    let adapter = Adapter::new(&app, dir.path().into())
        .with_debug_output(debug.clone())
        .with_device_id("emulator-6566")
        .with_settings_adb(a_scale_that_stays(dir.path()))
        .with_settings_ledger(smix_lease::store::LeaseDir::at(dir.path().join("leases")));
    let steps = "- setEnvironment:\n    textSize: extraLarge\n";
    let (line, _, record) = failed_outputs(adapter, &debug, steps, "setenvironment").await;
    assert_eq!(line["failure"]["judgesTheScreen"], false, "{line}");
    for (surface, failure) in [
        ("--json, the failure", &line["failure"]),
        ("the step's record", &record["outcome"]["failed"]),
    ] {
        assert_eq!(failure[READ_OUTCOME], "differs", "{surface}: {failure}");
        assert_eq!(failure[READ], "1.0", "{surface}: {failure}");
        let Some(rows) = failure["readBack"].as_array() else {
            panic!("{surface} has no readBack: {failure}");
        };
        assert_eq!(rows.len(), 1, "{surface}: {failure}");
        assert_eq!(rows[0]["setting"], "textSize", "{surface}: {failure}");
        assert_eq!(rows[0][READ_OUTCOME], "differs", "{surface}: {failure}");
        assert_eq!(rows[0][READ], "1.0", "{surface}: {failure}");
    }
}

/// A setting read back as another value says nothing of the screen, so an
/// optional block fails on it rather than skipping it.
#[tokio::test]
async fn an_optional_block_does_not_skip_a_setting_read_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let app = silent_app::SilentMockApp::default();
    let mut adapter = Adapter::new(&app, dir.path().into())
        .with_device_id("emulator-6566")
        .with_settings_adb(a_scale_that_stays(dir.path()))
        .with_settings_ledger(smix_lease::store::LeaseDir::at(dir.path().join("leases")));
    let flow = crate::parse_flow_yaml(
        "appId: com.t.p\n---\n- runFlow:\n    optional: true\n    commands:\n      \
         - setEnvironment:\n          textSize: extraLarge\n",
    )
    .unwrap();
    let failure = adapter
        .run(&flow)
        .await
        .expect_err("the setting read otherwise fails the block");
    let crate::RunError::Sdk(f) = &failure else {
        panic!("a failure of the step: {failure:?}");
    };
    assert_eq!(
        f.code,
        smix_sdk::FailureCode::AssertionFailed,
        "{}",
        f.message
    );
    assert!(
        f.message.starts_with("setEnvironment: textSize"),
        "{}",
        f.message
    );
}

/// A missed tap carries `read` too, and is still a verdict about the
/// screen: an optional block skips it, and `--json` says it judges the
/// screen.
#[tokio::test]
async fn a_missed_tap_that_carries_read_still_judges_the_screen() {
    let dir = tempfile::tempdir().unwrap();
    let app = silent_app::SilentMockApp {
        missed: vec![smix_sdk::describe_selector(&smix_sdk::id("go"))],
        ..Default::default()
    };
    let mut adapter = Adapter::new(&app, dir.path().into());
    let flow = crate::parse_flow_yaml(
        "appId: com.t.p\n---\n- runFlow:\n    optional: true\n    commands:\n      \
         - tapOn:\n          id: go\n",
    )
    .unwrap();
    adapter
        .run(&flow)
        .await
        .expect("the optional block skips the missed tap");
    assert_eq!(app.taps.lock().unwrap().len(), 1, "the tap was asked for");

    let debug = dir.path().join("debug");
    let adapter = Adapter::new(&app, dir.path().into()).with_debug_output(debug.clone());
    let (line, _, _) = failed_outputs(adapter, &debug, "- tapOn:\n    id: go\n", "tapon").await;
    assert_eq!(line["failure"]["code"], "TapMissed", "{line}");
    assert_eq!(line["failure"]["judgesTheScreen"], true, "{line}");
}
