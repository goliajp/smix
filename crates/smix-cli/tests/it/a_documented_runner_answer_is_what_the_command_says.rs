//! Two sentences the guide gives about a runner's answer, each driven
//! through the whole command: a change read back beside a recorded runner
//! that does not answer, and a `/health` that answers with an error the
//! runner wrote itself.
//!
//! Every ledger is in a machine directory of the test's own, the device is
//! a stand-in `adb` and the runners are ports this test binds.

use super::a_device_change_is_read_back::Host;
use super::a_later_look_reads_what_a_command_set::emulator_settings;
use super::a_recorded_runner_that_does_not_answer_is_said::{finished, sentence};
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;
use super::host_state_is_read_back::a_process_that_has_ended;
use super::only_a_runner_that_never_answered_is_exit_6::{flow, stopped};
use super::plain_runner::{Answer, runner};

/// "A change (`sim accessibility --<setting>`, …) is `verified: false`
/// and its `why` carries the sentence": the switch reads as asked on the
/// emulator, and what an app reads was not read.
#[test]
fn an_accessibility_change_beside_a_runner_that_does_not_answer_is_unverified() {
    let host = Host::new("unanswered-accessibility-change");
    host.adb(&emulator_settings(
        &host,
        0,
        "secure.font_weight_adjustment=0",
        "secure.font_weight_adjustment=300",
    ));
    // the runner's record names this process, so it stands; the device's
    // last holder has ended, so the command may take the device
    let port = super::nobody_listens::nobody_listens();
    let leases = smix_lease::store::LeaseDir::at(host.machine.join("leases"));
    let runner_up = smix_lease::Resource::AndroidRunner {
        port: port.port(),
        serial: EMULATOR.into(),
        proc: smix_lease::store::identify_self(),
        bundle: None,
    };
    smix_lease::store::add_resource(&leases, EMULATOR, runner_up).expect("record a runner");
    smix_lease::store::set_holder(&leases, EMULATOR, a_process_that_has_ended())
        .expect("name its holder");
    let said = finished(
        &host,
        &[
            "sim",
            "accessibility",
            "--device",
            EMULATOR,
            "--bold-text",
            "on",
        ],
    );
    assert_eq!(said["verb"], "sim accessibility", "{said}");
    assert_eq!(said["after"]["boldText"], true, "{said}");
    assert!(said["after"]["app"].is_null(), "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], sentence(&port, "what an app reads"), "{said}");
}

/// "the body whole when it is the runner's own `{"error", "message"}`":
/// a message longer than 200 characters, whose end says what happened.
#[test]
fn a_health_error_the_runner_wrote_itself_is_kept_whole() {
    let tail = "and the store was closed by the last session's teardown";
    let message = format!(
        "{} {tail}",
        "the session store could not be opened;".repeat(6)
    );
    assert!(message.chars().count() > 200, "{message}");
    let body =
        serde_json::json!({ "error": "session_store_closed", "message": message }).to_string();
    let (port, asked) = runner(
        &[("/health", Answer::new("500 Internal Server Error", &body))],
        Answer::new("200 OK", "{}"),
    );
    let port = port.to_string();
    let host = Host::new("runner-health-500-whole");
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
    let (said, error) = stopped(&out, "smix run on a runner whose health answers 500");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert_eq!(said["cause"], "host", "{said}");
    assert!(
        error.contains(&format!("runner /health returned status 500: {body}")),
        "the runner's own body is not whole in: {said}"
    );
}
