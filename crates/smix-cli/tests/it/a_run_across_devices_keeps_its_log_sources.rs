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
use super::federation_junit::{FAILED, asked, run_on_nodes_with, sent_to, ssh};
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
        let runs = asked.iter().filter(|c| c.starts_with(node)).count();
        assert_eq!(runs, 1, "{node}: {asked:?}");
        let sent = sent_to(&host, node.trim_end());
        assert!(sent.contains(METRO[1]), "{node}: {sent}");
        assert!(!asked.concat().contains(METRO[1]), "{asked:?}");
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

fn with_config(host: &Host, text: &str) {
    let smix = host.dir.path().join(".smix");
    std::fs::create_dir_all(&smix).expect("the temp dir is writable");
    std::fs::write(smix.join("config.yaml"), text).expect("the temp dir is writable");
}

/// The nodes' own checkouts need not hold the file, so what it says goes
/// with the run; a flag typed here is the one that goes instead.
#[test]
fn each_node_is_given_what_the_configuration_file_says() {
    let roster = ROSTER.replace("host: lost", "host: also-near");
    for (typed, url) in [(&[][..], "ws://in.the.file/hot"), (&METRO[..], METRO[1])] {
        let host = Host::new("nodes-metro-file");
        with_config(
            &host,
            "metroLog: { url: 'ws://in.the.file/hot', allowlist: ['^let pass'] }\n",
        );
        ssh(
            &host,
            &smix_adapter_maestro::junit_document(&[FAILED.into()]),
            3,
        );
        let out = run_on_nodes_with(&host, &roster, typed);
        assert_eq!(out.status.code(), Some(3), "{}", text(&out));
        let asked = asked(&host);
        for node in ["near ", "also-near "] {
            let sent = sent_to(&host, node.trim_end());
            assert!(sent.contains(&format!("\"url\":\"{url}\"")), "{sent}");
            assert!(sent.contains("\"allowlist\":[\"^let pass\"]"), "{sent}");
            // a URL can hold a token, and the line is in two process lists
            assert!(!asked.concat().contains("ws://"), "{node}: {asked:?}");
        }
    }
}

/// Refused as the flag is, and named by where it stands.
#[test]
fn a_source_in_the_configuration_file_is_refused_where_the_flag_is() {
    let host = Host::new("metro-file-refused");
    let flow = flow(&host);
    let roster = host.at("nodes.yaml");
    let named = "metroLog.url of .smix/config.yaml";
    let folder = format!("metroLog: {{ url: 'file://{}' }}\n", host.at("."));
    let nodes = &["run", "--nodes", &roster, &flow][..];
    let one = &["run", "--platform", "ios", &flow][..];
    let far = &["--host", "far-host", "run", &flow][..];
    let rows = [
        (nodes, "metroLog: { url: '-' }\n", "what is piped into"),
        (
            nodes,
            "metroLog: { url: 'file:///x' }\n",
            "file://: the file",
        ),
        (one, folder.as_str(), "is a directory"),
    ];
    for (line, config, why) in rows {
        with_config(&host, config);
        let out = host.run(line);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(USAGE), "{config}: {said}");
        assert!(
            said.contains(named) && said.contains(why),
            "{config}: {said}"
        );
    }
    with_config(&host, "metroLog: { uri: x }\n");
    for line in [nodes, one, far] {
        let out = host.run(line);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(USAGE), "{line:?}: {said}");
        assert!(
            said.contains(".smix/config.yaml: `metroLog.uri` is not a key of it"),
            "{line:?}: {said}"
        );
    }
}

/// A refusal before the first flow still answers for each of them.
#[test]
fn a_broken_configuration_file_answers_for_every_flow_with_json() {
    let host = Host::new("metro-file-json");
    let flows = [flow(&host), host.at("second.yaml")];
    with_config(&host, "metroLog: { uri: x }\n");
    each_is_answered(&host, &flows, &[]);
    each_is_answered(&host, &flows, &["--host", "far-host"]);
    // a pipe is no source for several devices
    with_config(&host, "metroLog: { url: '-' }\n");
    let two = ["--device", "SIM-1", "--also-device", "SIM-2"];
    each_is_answered(&host, &flows, &[&two[..], &["--parallel", "2"]].concat());
}

fn each_is_answered(host: &Host, flows: &[String; 2], more: &[&str]) {
    let line = ["run", "--json", "--platform", "ios", &flows[0], &flows[1]];
    let out = host.run(&[&line, more].concat());
    assert_eq!(out.status.code(), Some(USAGE), "{more:?}: {}", text(&out));
    let said: Vec<serde_json::Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).expect("an object a line"))
        .collect();
    assert_eq!(said.len(), 2, "{more:?}: {said:?}");
    for (one, flow) in said.iter().zip(flows) {
        assert_eq!(one["flow"], flow.as_str(), "{one}");
        assert_eq!(one["cause"], "flow", "{one}");
    }
}
