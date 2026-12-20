//! `smix run --parallel` hands `--app-log` and `--log-file` to the run of
//! each device, and `--nodes` hands `--app-log` to every node and refuses
//! `--log-file` by name.
//!
//! Both were dropped without a word for every device: a parallel run's
//! `expect: signal` read no log at all. The proof the flag reached each
//! device's run is that run's own refusal of `--app-log` for a physical
//! iPhone, which it gives before any device, lease or runner is asked.
//! The two iPhones are made up and registered on an isolated machine
//! directory.

use super::a_check_that_does_not_hold_is_a_failure::ROSTER;
use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::federation_junit::{FAILED, asked, run_on_nodes_with, ssh};
use super::only_a_runner_that_never_answered_is_exit_6::flow;

const IPHONES: [&str; 2] = ["00000000-00000000005A1E03", "00000000-00000000005A1E04"];
const USAGE: i32 = 2;

fn host(tag: &str) -> Host {
    let host = Host::new(tag);
    for (n, udid) in IPHONES.iter().enumerate() {
        let name = format!("made-up-iphone-{n}");
        let out = host.run(&[
            "sim",
            "register",
            &name,
            "--device",
            udid,
            "--kind",
            "physical-ios",
        ]);
        assert_eq!(out.status.code(), Some(0), "register: {}", text(&out));
    }
    host
}

#[test]
fn each_device_of_a_parallel_run_is_given_app_log() {
    let host = host("parallel-app-log");
    let flows = [flow(&host), host.at("second.yaml")];
    std::fs::copy(&flows[0], &flows[1]).unwrap();
    let nobody = super::nobody_listens::nobody_listens();
    let out = host
        .command(&[
            "run",
            "--platform",
            "ios",
            "--device",
            "made-up-iphone-0",
            "--also-device",
            "made-up-iphone-1",
            "--parallel",
            "2",
            "--app-log",
            &flows[0],
            &flows[1],
        ])
        // each device's run is a child that is given no --runner-port and
        // reads this instead: no run may fall back to a default port
        .env("SMIX_RUNNER_PORT", &nobody)
        .output()
        .expect("smix runs");
    let said = text(&out);
    assert_eq!(out.status.code(), Some(USAGE), "{said}");
    for n in 0..IPHONES.len() {
        let refusal = format!(
            "--app-log reads the app's own log on its device, and made-up-iphone-{n} is a \
             physical iPhone or iPad"
        );
        assert!(
            said.contains(&refusal),
            "device {n} was not given --app-log: {said}"
        );
    }
    assert_eq!(host.asked_xcrun(), Vec::<String>::new());
}

#[test]
fn each_node_is_given_app_log_only_when_the_run_was() {
    let roster = ROSTER.replace("host: lost", "host: also-near");
    for (extra, given) in [(&["--app-log"][..], true), (&[][..], false)] {
        let host = Host::new("nodes-app-log");
        ssh(
            &host,
            &smix_adapter_maestro::junit_document(&[FAILED.into()]),
            3,
        );
        let out = run_on_nodes_with(&host, &roster, extra);
        assert_eq!(out.status.code(), Some(3), "{}", text(&out));
        let asked = asked(&host);
        for node in ["near ", "also-near "] {
            let runs: Vec<&String> = asked.iter().filter(|c| c.starts_with(node)).collect();
            assert_eq!(runs.len(), 1, "one run on {node}: {asked:?}");
            assert_eq!(runs[0].contains("--app-log"), given, "{runs:?}");
        }
    }
}

#[test]
fn a_run_across_nodes_refuses_a_log_file_by_name() {
    let host = Host::new("nodes-log-file");
    let flow = flow(&host);
    let roster = host.at("nodes.yaml");
    let tail = host.at("metro.log");
    let out = host
        .command(&["run", "--nodes", &roster, "--log-file", &tail, &flow])
        .output()
        .expect("smix runs");
    let said = text(&out);
    assert_eq!(out.status.code(), Some(USAGE), "{said}");
    assert!(said.contains("smix run --nodes --log-file"), "{said}");
    assert!(said.contains("another machine"), "{said}");
}

/// A Metro server's URL is something every run can connect to.
const METRO: [&str; 2] = ["--metro-log-url", "ws://127.0.0.1:8081/hot"];

#[test]
fn each_node_is_given_the_metro_url() {
    let host = Host::new("nodes-metro-url");
    let roster = ROSTER.replace("host: lost", "host: also-near");
    ssh(
        &host,
        &smix_adapter_maestro::junit_document(&[FAILED.into()]),
        3,
    );
    let out = run_on_nodes_with(&host, &roster, &METRO);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out));
    let asked = asked(&host);
    for node in ["near ", "also-near "] {
        let given = asked
            .iter()
            .filter(|c| c.starts_with(node) && c.contains(METRO[0]) && c.contains(METRO[1]));
        assert_eq!(given.count(), 1, "{node}: {asked:?}");
    }
}

/// Read off a child's own refusal: `file://` of something that is no
/// regular file is refused by the run that was given it.
#[test]
fn each_device_of_a_parallel_run_is_given_the_metro_url() {
    let host = host("parallel-metro-url");
    let flows = [flow(&host), host.at("second.yaml")];
    std::fs::copy(&flows[0], &flows[1]).unwrap();
    let folder = format!("file://{}", host.at("."));
    let nobody = super::nobody_listens::nobody_listens();
    let out = host
        .command(&[
            "run",
            "--platform",
            "ios",
            "--device",
            "made-up-iphone-0",
            "--also-device",
            "made-up-iphone-1",
            "--parallel",
            "2",
            "--metro-log-url",
            &folder,
            &flows[0],
            &flows[1],
        ])
        .env("SMIX_RUNNER_PORT", &nobody)
        .output()
        .expect("smix runs");
    let said = text(&out);
    assert_eq!(out.status.code(), Some(USAGE), "{said}");
    assert_eq!(said.matches("is a directory").count(), 2, "{said}");
}
