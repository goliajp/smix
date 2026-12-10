//! Exit 6 says one thing: no runner answered on the port the command
//! resolved. `smix run` also gave it to a port that reaches another device
//! and to a runner that answered and could not open a session, so a harness
//! that started a runner on 6 started one beside a runner that was up.

use super::a_device_change_is_read_back::{Host, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::{Answer, runner};

/// The command ran and did not do what was asked.
const FAILED: i32 = 1;

/// The one object a `smix run --json` that stopped before its flow printed.
pub(super) fn stopped(out: &std::process::Output, what: &str) -> (serde_json::Value, String) {
    let said = object(out, what);
    assert_eq!(said["ok"], false, "{what}: {said}");
    let error = said["error"]
        .as_str()
        .unwrap_or_else(|| panic!("{what} failed and its `error` says nothing: {said}"))
        .to_string();
    (said, error)
}

/// The class the one attempt of the one flow `host` ran was recorded
/// under, read the way `smix diagnostic dump` gives it to a harness.
fn recorded_class(host: &Host) -> String {
    let nobody = super::nobody_listens::nobody_listens();
    let out = host
        .command(&["diagnostic", "dump", "--json", "--runner-port", &nobody])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let said = object(&out, "smix diagnostic dump");
    let flows = said["runner"]["recentFlows"]
        .as_array()
        .unwrap_or_else(|| panic!("the dump lists no flows: {said}"));
    assert_eq!(flows.len(), 1, "one flow ran on this machine: {said}");
    let attempts = flows[0]["attempts"]
        .as_array()
        .unwrap_or_else(|| panic!("the flow lists no attempts: {said}"));
    assert_eq!(attempts.len(), 1, "the flow ran once: {said}");
    assert_eq!(attempts[0]["status"], "error", "{said}");
    attempts[0]["errorClass"]
        .as_str()
        .unwrap_or_else(|| panic!("the failed attempt has no class: {said}"))
        .to_string()
}

/// What the attempt record calls a run stopped by a runner that answered.
const REFUSED: &str = "RUNNER_REFUSED";

pub(super) fn flow(host: &Host) -> String {
    let flow = host.at("ok.yaml");
    std::fs::write(&flow, "appId: jp.example.app\n---\n- tapOn: go\n").unwrap();
    flow
}

#[test]
fn a_runner_port_that_reaches_another_device_is_a_failure_and_not_a_missing_runner() {
    let port = super::nobody_listens::nobody_listens();
    let host = Host::new("port-of-another");
    host.adb(&format!(
        "*forward\\ --list*) echo 'emulator-5556 tcp:{port} tcp:22087'; exit 0;;\n{}",
        listed()
    ));
    let flow = flow(&host);
    // a device smix did not start is driven only once somebody took it on
    let claimed = host.run(&["lease", "claim", "--device", EMULATOR, "--reason", "a test"]);
    assert_eq!(claimed.status.code(), Some(0), "{}", text(&claimed));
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
    // no adb server: the forwards are read from the stand-in `adb`
    let nobody = super::nobody_listens::nobody_listens();
    let out = host
        .command(&line)
        .env("ANDROID_ADB_SERVER_PORT", &nobody)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let (said, error) = stopped(&out, "smix run on a port of another device");
    assert!(
        error.contains("emulator-5556") && error.contains(EMULATOR),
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
    assert_eq!(
        recorded_class(&host),
        REFUSED,
        "no file failed to be read: the port reaches another device"
    );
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
        asked.targets().iter().any(|t| t.ends_with("/session/open")),
        "the runner was never asked for a session: {:?}: {}",
        asked.targets(),
        text(&out)
    );
    let (said, message) = stopped(&out, "smix run on a runner that opens no session");
    assert_eq!(
        out.status.code(),
        Some(FAILED),
        "the runner answered: it is not a runner that never answered: {}",
        text(&out)
    );
    assert_eq!(said["cause"], "host", "{said}");
    assert!(
        message.contains("the runner on that port says it is 1.0.9")
            && message.contains(env!("CARGO_PKG_VERSION")),
        "the failure names neither the runner's version nor this CLI's: {said}"
    );
    assert_eq!(
        recorded_class(&host),
        REFUSED,
        "no file failed to be read: the runner opened no session"
    );
}

#[test]
fn a_flow_file_that_cannot_be_read_is_recorded_as_a_failure_to_read() {
    let (port, asked) = runner(
        &[],
        Answer::new("404 Not Found", r#"{"ok":false,"error":"not_found"}"#),
    );
    let port = port.to_string();
    let host = Host::new("flow-not-there");
    let missing = host.at("not-there.yaml");
    let out = host
        .command(&["run", "--platform", "ios", "--runner-port", &port, &missing])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(FAILED), "{}", text(&out));
    assert_eq!(
        asked.targets(),
        Vec::<String>::new(),
        "a flow that was never read asked a runner: {}",
        text(&out)
    );
    assert_eq!(recorded_class(&host), "FLOW_IO_ERROR", "{}", text(&out));
}

/// A runner that answers `/health` with 500 answered: the failure carries
/// the status and what it said, and is not the code that starts a runner.
#[test]
fn a_runner_whose_health_answers_500_is_a_failure_with_its_status_and_body() {
    let (port, asked) = runner(
        &[(
            "/health",
            Answer::new("500 Internal Server Error", "the session store is closed"),
        )],
        Answer::new("200 OK", "{}"),
    );
    let port = port.to_string();
    let host = Host::new("runner-health-500");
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
        asked.targets().iter().any(|t| t.ends_with("/health")),
        "the runner's health was never asked: {:?}: {}",
        asked.targets(),
        text(&out)
    );
    let (said, message) = stopped(&out, "smix run on a runner whose health answers 500");
    assert_eq!(
        out.status.code(),
        Some(FAILED),
        "the runner answered: it is not a runner that never answered: {}",
        text(&out)
    );
    assert_eq!(said["cause"], "host", "{said}");
    assert!(
        message.contains("runner /health returned status 500: the session store is closed"),
        "{said}"
    );
    assert!(
        !message.contains(smix_runner_client::NEVER_ANSWERED) && !message.contains("unreachable"),
        "{said}"
    );
}
