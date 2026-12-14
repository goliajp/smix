//! A runner that took a request of `smix run` and closed the connection
//! without answering stopped mid-request, wherever in the run that was:
//! the run exits 6, read from the mark the runner client's error leaves on
//! the failure, never from its sentence.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::an_act_is_read_back::{BUTTON, android_runner, android_screen, button, json};
use super::plain_runner::{Answer, Asked, runner};
use serde_json::json as value;
use std::process::Output;

/// The code for a runner that is not there to answer.
const NO_RUNNER: i32 = 6;

/// The sentence of a request that went out and got no answer.
const UNANSWERED: &str = "the request was sent and no answer came back";

fn health() -> Answer {
    json(value!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") }))
}

/// `smix run --json` of `flow` on `platform`'s runner at `port`.
fn run(host: &Host, platform: &str, port: u16, flow: &str) -> Output {
    let path = host.at("flow.yaml");
    std::fs::write(&path, flow).expect("write the flow");
    let port = port.to_string();
    let line = [
        "run",
        "--platform",
        platform,
        "--runner-port",
        &port,
        "--json",
        &path,
    ];
    host.command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs")
}

/// How many times `asked` holds `request`.
fn count(asked: &Asked, request: &str) -> usize {
    asked.methods().iter().filter(|m| *m == request).count()
}

#[test]
fn an_ios_runner_that_hung_up_on_bringing_the_app_to_the_front_is_exit_6() {
    let host = Host::new("hung-up-foreground");
    let session = value!({ "sessionId": "S1", "activatedOnce": true });
    let (port, asked) = runner(
        &[
            ("/health", health()),
            ("/session/open", json(session)),
            ("/foreground", Answer::new("200 OK", "").hangs_up()),
        ],
        Answer::new("200 OK", r#"{"ok":true}"#),
    );
    let out = run(
        &host,
        "ios",
        port,
        "appId: jp.example.app\n---\n- tapOn: go\n",
    );
    // the session opened: the runner was there before it hung up
    assert_eq!(
        count(&asked, "POST /session/open"),
        1,
        "{:?}",
        asked.methods()
    );
    assert!(
        count(&asked, "POST /foreground") >= 1,
        "the app was never brought to the front: {:?}: {}",
        asked.methods(),
        text(&out)
    );
    assert_eq!(
        out.status.code(),
        Some(NO_RUNNER),
        "the runner hung up on /foreground: {}",
        text(&out)
    );
    let said = object(&out, "smix run on a runner that hung up on /foreground");
    assert_eq!(said["ok"], false, "{said}");
    let error = said["error"].as_str().expect("a sentence");
    assert!(
        error.contains("foreground(jp.example.app) failed") && error.contains(UNANSWERED),
        "{said}"
    );
}

#[test]
fn an_android_runner_that_hung_up_on_a_flow_s_tap_is_exit_6() {
    let host = Host::new("hung-up-flow-tap");
    let (port, asked) = android_runner(&[
        ("/health", health()),
        ("/tree", android_screen(value!([button()]))),
        ("/tap-at-norm-coord", Answer::new("200 OK", "").hangs_up()),
    ]);
    let flow = format!("appId: jp.example.app\n---\n- tapOn: {{ id: {BUTTON} }}\n");
    let out = run(&host, "android", port, &flow);
    assert!(
        count(&asked, "GET /tree") >= 1,
        "the runner was never asked for the screen: {:?}: {}",
        asked.methods(),
        text(&out)
    );
    assert_eq!(
        count(&asked, "POST /tap-at-norm-coord"),
        1,
        "the tap went out once and was not sent again: {:?}",
        asked.methods()
    );
    assert_eq!(
        out.status.code(),
        Some(NO_RUNNER),
        "the runner hung up on the flow's tap: {}",
        text(&out)
    );
    let said = object(&out, "smix run on a runner that hung up on a tap");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["failure"]["stepIndex"], 1, "{said}");
    let message = said["failure"]["message"].as_str().expect("a sentence");
    assert!(message.contains(UNANSWERED), "{said}");
}
