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
        let flow = crate::parse_flow_yaml(&format!("appId: com.t.p\n---\n{steps}")).unwrap();
        let mut adapter = Adapter::new(&app, dir.path().into()).with_debug_output(debug.clone());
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
        };
        let line = json_failure_line(
            Path::new("flow.yaml"),
            &failure,
            adapter.stopped_in_step(),
            &recorded,
            &timing,
        );
        write_debug_output(
            &debug,
            Path::new("flow.yaml"),
            &Err(failure),
            &recorded,
            &timing,
        )
        .unwrap();
        let read = |name: &str| -> Value {
            serde_json::from_str(&std::fs::read_to_string(debug.join(name)).unwrap()).unwrap()
        };
        let summary = read("run-summary.json");
        let record = read(&format!("step-1-{verb}.json"));
        for (surface, entry) in [
            ("--json, the failure", &line["failure"]),
            ("--json, the step", &line["timing"]["steps"][0]),
            ("run-summary.json, the step", &summary["timing"]["steps"][0]),
            ("the step's record", &record["outcome"]["failed"]),
        ] {
            assert_eq!(said(entry), want, "{steps}: {surface}: {entry}");
        }
        walked += 1;
    }
    assert_eq!(walked, 4);
}
