//! A flow's `inputText` into a point (a flow built in code: YAML keeps a
//! point out of `inputText`) reaches the runner with the point as
//! its target, iOS's `tapped.point` or Android's box of no size, and is
//! never called matched unless the runner judged the focus at that place.
//! The field is emptied first: iOS in the same `/fill`, Android by a
//! `/clear-text` that names the place too, and nothing more is sent when
//! that clear is refused.

use std::time::Duration;

use serde_json::{Value, json};
use smix_adapter_maestro::{Adapter, RunError, RunStepReport, Step, parse_flow_yaml};
use smix_driver::settle::Settle;
use smix_driver::{Platform, ReadOutcome};
use smix_sdk::{
    AndroidDeviceControl, AndroidDriver, App, HttpRunnerClient, SimctlClient, SimctlDriver,
};
use smix_selector::Selector;

use crate::plain_runner::{Answer, Asked, runner};

fn screen() -> String {
    json!({
        "rawType": "application", "label": null, "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0}, "children": []
    })
    .to_string()
}

fn route(platform: Platform) -> &'static str {
    match platform {
        Platform::Ios => "/fill",
        _ => "/input-text",
    }
}

/// An Android clear that emptied the field at the place.
fn emptied() -> Value {
    json!({"ok": true, "status": "ok", "held": 0, "heldLength": 0, "beforeLength": 4,
        "focusJudged": "inBox"})
}

/// An app on `platform` whose fill answers `answer`, and whose Android clear
/// answers `clear`.
fn app(platform: Platform, clear: Value, answer: Value) -> (App, Asked) {
    let ok = |body: Value| Answer::new("200 OK", body.to_string());
    let (port, asked) = runner(
        &[
            ("/tree", Answer::new("200 OK", screen())),
            (
                "/tap-at-norm-coord",
                ok(json!({"ok": true, "complete": true})),
            ),
            ("/clear-text", ok(clear)),
            (route(platform), ok(answer)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let app = match platform {
        Platform::Ios => App::new(SimctlDriver::new(client), SimctlClient::new()),
        _ => App::new_with(
            Box::new(AndroidDriver::new(client)),
            Box::new(AndroidDeviceControl::new()),
        ),
    };
    (app.with_settle(Settle::new(Duration::ZERO, 1)), asked)
}

/// The typing requests sent, `want` in order, each checked to name the place
/// and nothing else as its target; iOS's one `/fill` also clears.
fn assert_the_place_was_the_target(platform: Platform, asked: &Asked, want: &[&str]) {
    let log = asked.lock().expect("log");
    let sent: Vec<&(String, Value)> = log
        .iter()
        .filter(|(p, _)| matches!(p.as_str(), "/fill" | "/clear-text" | "/input-text"))
        .collect();
    let paths: Vec<&str> = sent.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, want, "{log:?}");
    for (_, body) in sent {
        match platform {
            Platform::Ios => {
                assert_eq!(body["tapped"], json!({"point": [0.25, 0.5]}), "{body}");
                assert_eq!(body["clearFirst"], json!(true), "{body}");
                assert!(body.get("focusRect").is_none(), "{body}");
            }
            _ => {
                assert_eq!(body["focusRect"], json!([0.25, 0.5, 0.0, 0.0]), "{body}");
                assert!(body.get("tapped").is_none(), "{body}");
            }
        }
    }
}

async fn run(app: &App) -> Result<smix_adapter_maestro::RunReport, RunError> {
    run_by(app, "type").await
}

async fn run_by(app: &App, method: &str) -> Result<smix_adapter_maestro::RunReport, RunError> {
    // YAML keeps a point out of `inputText`; a flow built in code can hold one
    let mut flow = parse_flow_yaml(&format!(
        "appId: com.t\n---\n- inputText: {{ id: f, text: abc, method: {method} }}\n"
    ))
    .expect("the flow parses");
    let point = Selector::Point { nx: 0.25, ny: 0.5 };
    match &mut flow.steps[..] {
        [Step::InputTextInto(args)] => args.selector = point,
        [Step::SetText(args)] => args.selector = Some(point),
        other => panic!("{other:?}"),
    }
    let base = tempfile::tempdir().expect("a base directory");
    Adapter::new(app, base.path().to_path_buf())
        .run(&flow)
        .await
}

#[tokio::test]
async fn a_point_with_the_focus_elsewhere_is_refused() {
    let elsewhere = json!({"ok": false, "error": "focus_not_in_target",
        "focused": {"identifier": "other-field", "type": "textField", "frame": [10, 20, 100, 50]},
        "waitedMs": 6000, "saw": "the focus was in other-field"});
    let mut walked = 0;
    for (platform, want) in [
        (Platform::Ios, &["/fill"][..]),
        // the clear is refused at the place, and no text follows it
        (Platform::Android, &["/clear-text"][..]),
    ] {
        let (app, asked) = app(platform, elsewhere.clone(), elsewhere.clone());
        let ran = run(&app).await;
        let Err(RunError::Sdk(refused)) = ran else {
            panic!("{platform:?}: {ran:?}");
        };
        assert!(refused.focus.is_some(), "{platform:?}: {refused:?}");
        assert!(refused.typed.is_none(), "{platform:?}: {refused:?}");
        assert_the_place_was_the_target(platform, &asked, want);
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn a_point_read_without_a_judgement_is_unread() {
    let unjudged = json!({"ok": true, "method": "setText", "readOutcome": "matched",
        "beforeLength": 0, "heldLength": 3, "typedLength": 3});
    let mut walked = 0;
    for (platform, want) in [
        (Platform::Ios, &["/fill"][..]),
        (Platform::Android, &["/clear-text", "/input-text"][..]),
    ] {
        let (app, asked) = app(platform, emptied(), unjudged.clone());
        let report = run(&app).await.expect("an unread fill passes");
        let [RunStepReport::Typed(read)] = &report.steps[..] else {
            panic!("{platform:?}: {:?}", report.steps);
        };
        assert_eq!(read.read_outcome(), ReadOutcome::Unread, "{platform:?}");
        assert_eq!(read.unread_because(), Some("focus_not_judged"));
        assert_the_place_was_the_target(platform, &asked, want);
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn a_step_that_sets_its_text_asks_for_a_clear_without_keys() {
    let matched = |method| {
        json!({"ok": true, "method": method, "readOutcome": "matched",
        "beforeLength": 0, "heldLength": 3, "typedLength": 3, "focusJudged": "inBox"})
    };
    for (method, set_first) in [("setText", Some(&Value::Bool(true))), ("type", None)] {
        let (app, asked) = app(Platform::Android, emptied(), matched(method));
        run_by(&app, method).await.expect("typed");
        assert_the_place_was_the_target(Platform::Android, &asked, &["/clear-text", "/input-text"]);
        let log = asked.lock().expect("log");
        let body = |route: &str| &log.iter().find(|(p, _)| p == route).expect("sent").1;
        assert_eq!(body("/input-text")["method"], method);
        assert_eq!(body("/clear-text").get("setFirst"), set_first, "{method}");
    }
}
