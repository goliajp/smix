use super::*;
use serde_json::{Value, json};
use smix_sdk::{HttpRunnerClient, SimctlClient, SimctlDriver};

#[path = "../../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;

fn json_answer(value: Value) -> plain_runner::Answer {
    plain_runner::Answer::new("200 OK", value.to_string())
}

fn tree() -> Value {
    let field = json!({
        "identifier": "f", "label": "Field", "rawType": "textField", "role": "textField",
        "enabled": true, "selected": false, "hasFocus": true, "visible": true,
        "bounds": {"x": 20, "y": 30, "w": 100, "h": 40}, "children": []
    });
    json!({
        "rawType": "application", "enabled": true, "selected": false, "hasFocus": false,
        "visible": true, "bounds": {"x": 0, "y": 0, "w": 400, "h": 800}, "children": [field]
    })
}

#[tokio::test]
async fn a_flow_sends_its_reading_expectation_and_reports_the_drivers_failure() {
    for (step, text, reads, read, secret) in [
        (
            "{ id: f, text: hello, reads: Hello }",
            "hello",
            "Hello",
            "HELLO",
            false,
        ),
        (
            "{ id: f, secret: P, readsSecret: R }",
            "hunter2",
            "hunter-2",
            "HUNTER2",
            true,
        ),
    ] {
        let (port, asked) = plain_runner::runner(
            &[
                ("/tree", json_answer(tree())),
                (
                    "/display",
                    json_answer(json!({"width": 400, "height": 800, "pixelsPerPoint": 1})),
                ),
                (
                    "/tap-at-norm-coord",
                    json_answer(json!({"ok": true, "complete": true, "chain": [{
                        "identifier": "f", "label": "Field",
                        "frame": {"x": 20, "y": 30, "w": 100, "h": 40}
                    }]})),
                ),
                (
                    "/fill",
                    json_answer(json!({
                        "ok": false, "error": "text_did_not_land", "readOutcome": "differs",
                        "masked": false, "identifiedBy": "identifier", "focusJudged": "in",
                        "typedLength": text.len(), "beforeLength": 0, "heldLength": read.len(), "heldText": read,
                    })),
                ),
            ],
            plain_runner::Answer::new("404 Not Found", ""),
        );
        let mut http = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
        http.set_session_id("test-session");
        let app = App::new(SimctlDriver::new(http), SimctlClient::new());
        let dir = tempfile::tempdir().unwrap();
        let flow =
            crate::parse_flow_yaml(&format!("appId: com.t\n---\n- inputText: {step}\n")).unwrap();
        let mut adapter = Adapter::new(&app, dir.path().into())
            .with_env([("P".into(), text.into()), ("R".into(), reads.into())].into());
        let failure = adapter.run(&flow).await.unwrap_err();
        assert_eq!(run_error_to_exit(&failure), 3);
        let timing = crate::RunTiming {
            total_ms: 0,
            setup_ms: 0,
            teardown_ms: 0,
            steps: adapter.step_timings().to_vec(),
        };
        let report = json_failure_line(
            Path::new("flow.yaml"),
            &failure,
            adapter.stopped_in_step(),
            &Recorded::default(),
            &timing,
        );
        assert_eq!(report["ok"], false);
        assert_eq!(report["failure"]["stepIndex"], 1);
        assert_eq!(report["failure"]["cause"], "app");
        assert_eq!(report["failure"]["code"], "ASSERTION_FAILED");
        let typed = &report["failure"]["typed"];
        assert_eq!(typed["readOutcome"], "differs");
        assert_eq!(typed["focusJudged"], "in");
        assert_eq!(
            typed["after"],
            json!({"chars": read.len(), "masked": false})
        );
        let shown = if secret {
            json!({"chars": read.len()})
        } else {
            json!(read)
        };
        assert_eq!(typed["read"], shown);
        let stderr = format!("error: {failure}");
        assert!(stderr.contains("ASSERTION_FAILED"), "{stderr}");
        for said in [report.to_string(), stderr] {
            if secret {
                for value in [text, reads, read] {
                    assert_eq!(said.matches(value).count(), 0, "{said}");
                }
            } else {
                assert!(said.matches(read).count() >= 1, "{said}");
                assert_eq!(said.matches("***").count(), 0, "{said}");
            }
        }
        let log = asked.lock().unwrap();
        let requests: Vec<_> = log.iter().filter(|(path, _)| path == "/fill").collect();
        assert_eq!(requests.len(), 1, "{log:?}");
        let mut request = json!({
            "selector": {"focused": true}, "text": text, "reads": reads,
            "clearFirst": true, "typingFrequency": 10, "readIntervalMs": 100,
            "readBoundMs": 3000, "clearBoundMs": 2000, "focusBoundMs": 6000,
            "tapped": {"identifier": "f", "label": "Field"},
        });
        if secret {
            request["secret"] = json!(true);
        }
        // the place of the tap goes beside the name
        let mut sent = requests[0].1.clone();
        let point = sent["tapped"]
            .as_object_mut()
            .and_then(|t| t.remove("point"));
        assert!(point.is_some_and(|p| p.is_array()), "{sent}");
        assert_eq!(sent, request);
    }
}

/// An app over a runner whose field reads `HELLO` after `hello` is typed.
fn reads_otherwise() -> App {
    let (port, _) = plain_runner::runner(
        &[
            ("/tree", json_answer(tree())),
            (
                "/display",
                json_answer(json!({"width": 400, "height": 800, "pixelsPerPoint": 1})),
            ),
            (
                "/tap-at-norm-coord",
                json_answer(json!({"ok": true, "complete": true, "chain": [{
                    "identifier": "f", "label": "Field",
                    "frame": {"x": 20, "y": 30, "w": 100, "h": 40}
                }]})),
            ),
            (
                "/fill",
                json_answer(json!({
                    "ok": false, "error": "text_did_not_land", "readOutcome": "differs",
                    "masked": false, "identifiedBy": "identifier", "focusJudged": "in",
                    "typedLength": 5, "beforeLength": 0, "heldLength": 5, "heldText": "HELLO",
                })),
            ),
        ],
        plain_runner::Answer::new("404 Not Found", ""),
    );
    let mut http = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    http.set_session_id("test-session");
    App::new(SimctlDriver::new(http), SimctlClient::new())
}

/// A field that reads other text than was typed carries `read`, and is
/// still a verdict about the screen: an optional block skips it with what
/// the field read, and `--json` says it judges the screen.
#[tokio::test]
async fn a_field_that_reads_other_text_still_judges_the_screen() {
    let app = reads_otherwise();
    let dir = tempfile::tempdir().unwrap();
    let flow = crate::parse_flow_yaml(
        "appId: com.t\n---\n- runFlow:\n    optional: true\n    commands:\n      \
         - inputText: { id: f, text: hello }\n",
    )
    .unwrap();
    let report = Adapter::new(&app, dir.path().into())
        .run(&flow)
        .await
        .expect("the optional block skips the field's other text");
    let Some(RunStepReport::Skipped { typed, .. }) = report.steps.first() else {
        panic!("the block is skipped: {report:?}");
    };
    assert!(typed.is_some(), "the skip keeps what the field read");

    let flow =
        crate::parse_flow_yaml("appId: com.t\n---\n- inputText: { id: f, text: hello }\n").unwrap();
    let mut adapter = Adapter::new(&app, dir.path().into());
    let failure = adapter.run(&flow).await.unwrap_err();
    let RunError::Sdk(f) = &failure else {
        panic!("a failure of the step: {failure:?}");
    };
    assert_eq!(
        f.code,
        smix_sdk::FailureCode::AssertionFailed,
        "{}",
        f.message
    );
    assert!(f.read.is_some(), "the failure carries what was read");
    let line = json_failure_line(
        Path::new("flow.yaml"),
        &failure,
        adapter.stopped_in_step(),
        &Recorded::default(),
        &crate::RunTiming {
            total_ms: 0,
            setup_ms: 0,
            teardown_ms: 0,
            steps: adapter.step_timings().to_vec(),
        },
    );
    assert_eq!(line["failure"]["judgesTheScreen"], true, "{line}");
}
