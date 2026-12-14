//! `smix run --app-log` on a physical iPhone or iPad is refused before
//! anything runs, as the command line's fault, in the platform table's
//! words for that device's log.
//!
//! The app's log was read with `simctl spawn <udid> log stream` for any
//! iOS device; a phone is no simulator, simctl could not start, what it
//! said went nowhere, and every `expect: signal` after it reported a line
//! never seen. The iPhone here is made up and registered on an isolated
//! machine directory; the runner port is one nobody listens on.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::only_a_runner_that_never_answered_is_exit_6::flow;
use smix_sdk::device_control::{Availability, command_availability};
use smix_simctl::registry::DeviceKind;

const IPHONE: &str = "00000000-00000000005A1E02";
const USAGE: i32 = 2;

pub(super) fn host(tag: &str) -> Host {
    let host = Host::new(tag);
    let out = host.run(&[
        "sim",
        "register",
        "made-up-iphone",
        "--device",
        IPHONE,
        "--kind",
        "physical-ios",
    ]);
    assert_eq!(out.status.code(), Some(0), "register: {}", text(&out));
    host
}

pub(super) fn run(host: &Host, extra: &[&str]) -> std::process::Output {
    let nobody = super::nobody_listens::nobody_listens();
    let flow = flow(host);
    let mut line = vec![
        "run",
        "--platform",
        "ios",
        "--device",
        "made-up-iphone",
        "--runner-port",
        &nobody,
    ];
    line.extend_from_slice(extra);
    line.push(&flow);
    host.command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs")
}

#[test]
fn app_log_on_a_physical_iphone_is_a_usage_error_before_anything_is_asked() {
    let Some(Availability::RefusedByName { why, instead }) =
        command_availability("log", DeviceKind::PhysicalIos)
    else {
        panic!("the table does not refuse a physical iPhone's log by name");
    };
    let host = host("app-log-on-an-iphone");
    let xcrun_before = host.asked_xcrun().len();
    let out = run(&host, &["--app-log"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(USAGE), "{said}");
    assert!(
        said.contains("--app-log reads the app's own log on its device, and made-up-iphone is a physical iPhone or iPad"),
        "{said}"
    );
    assert!(said.contains(why), "{said}");
    assert!(said.contains(&format!("Instead: {instead}")), "{said}");
    assert_eq!(
        host.asked_xcrun().len(),
        xcrun_before,
        "{:?}",
        host.asked_xcrun()
    );

    let json = run(&host, &["--app-log", "--json"]);
    assert_eq!(json.status.code(), Some(USAGE), "{}", text(&json));
    let answer = object(&json, "run --app-log on an iPhone");
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["cause"], "flow", "{answer}");
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.contains("--app-log reads"), "{answer}");
    assert_eq!(
        host.asked_xcrun().len(),
        xcrun_before,
        "{:?}",
        host.asked_xcrun()
    );
}

/// The premise: the same run without the flag gets past the refusal and
/// stops at the runner nobody answers for.
#[test]
fn the_same_run_without_app_log_is_not_refused() {
    let host = host("no-app-log-on-an-iphone");
    let out = run(&host, &[]);
    let said = text(&out);
    assert_ne!(out.status.code(), Some(USAGE), "{said}");
    assert!(!said.contains("--app-log reads"), "{said}");
}
