//! Exit 6 says one thing: no runner answered on the port the command
//! resolved. `smix run` also gave it to a port that reaches another device
//! and to a runner that answered and could not open a session, so a harness
//! that started a runner on 6 started one beside a runner that was up.

use super::a_device_change_is_read_back::{Host, listed};
use super::a_failure_says_whose_it_is::{failure, free_port};
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::{Answer, runner};

/// The command ran and did not do what was asked.
const FAILED: i32 = 1;

fn flow(host: &Host) -> String {
    let flow = host.at("ok.yaml");
    std::fs::write(&flow, "appId: jp.example.app\n---\n- tapOn: go\n").unwrap();
    flow
}

#[test]
fn a_runner_port_that_reaches_another_device_is_a_failure_and_not_a_missing_runner() {
    let port = free_port();
    let host = Host::new("port-of-another");
    host.adb(&format!(
        "*forward\\ --list*) echo 'emulator-5556 tcp:{port} tcp:22087'; exit 0;;\n{}",
        listed()
    ));
    let flow = flow(&host);
    let line = [
        "run",
        "--platform",
        "android",
        "--device",
        EMULATOR,
        "--runner-port",
        &port,
        "--json",
        &flow,
    ];
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let said = failure(&out, "smix run on a port of another device", "run");
    assert!(
        said["message"]
            .as_str()
            .is_some_and(|m| m.contains("emulator-5556") && m.contains(EMULATOR)),
        "the refusal names neither device: {said}"
    );
    assert_eq!(
        out.status.code(),
        Some(FAILED),
        "a port that reaches another device is a refusal, not a runner that never \
         answered: {}",
        text(&out)
    );
    // what `adb forward --list` holds is a record of this machine
    assert_eq!(said["cause"], "host", "{said}");
}

#[test]
fn a_runner_that_answered_and_opens_no_session_is_a_failure_that_names_its_version() {
    let (port, asked) = runner(
        &[(
            "/health",
            Answer::new("200 OK", r#"{"ok":true,"runnerVersion":"1.0.9"}"#),
        )],
        Answer::new("404 Not Found", r#"{"ok":false,"error":"not_found"}"#),
    );
    let port = port.to_string();
    let host = Host::new("runner-too-old");
    let flow = flow(&host);
    let line = [
        "run",
        "--platform",
        "ios",
        "--runner-port",
        &port,
        "--json",
        &flow,
    ];
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert!(
        asked.targets().iter().any(|t| t == "/session/open"),
        "the runner was never asked for a session: {:?}: {}",
        asked.targets(),
        text(&out)
    );
    let said = failure(&out, "smix run on a runner that opens no session", "run");
    assert_eq!(
        out.status.code(),
        Some(FAILED),
        "the runner answered: it is not a runner that never answered: {}",
        text(&out)
    );
    assert_eq!(said["cause"], "host", "{said}");
    let message = said["message"].as_str().expect("checked by `failure`");
    assert!(
        message.contains("the runner on that port says it is 1.0.9")
            && message.contains(env!("CARGO_PKG_VERSION")),
        "the failure names neither the runner's version nor this CLI's: {said}"
    );
}
