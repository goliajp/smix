//! A command that checks the screen against something the caller supplied
//! fails when it does not match; a command that looks for something
//! answers what it found. Either way `--json` is one object, and one that
//! is not ok says whose failure it is.
//!
//! `wait-for` that ran out of time, `authoring diff-tree` with a
//! difference and a `run --nodes` with a failed node printed `ok: false`
//! with nobody named; `authoring suggest` that found nothing exited 1
//! for an empty answer.

use serde_json::{Value, json};

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{absent, android_runner, android_screen};
use super::every_command_answers_in_json::executable;
use super::plain_runner::{Answer, runner};

/// The keys every failure has, whatever the command adds.
const FAILURE_KEYS: [&str; 12] = [
    "cause",
    "code",
    "device",
    "hint",
    "message",
    "ok",
    "stepIndex",
    "suggestions",
    "verb",
    "visibleElements",
    "visibleTotal",
    "windows",
];

/// `said` is the whole failure shape with `own` beside it and nothing else.
fn is_a_failure_with(said: &Value, own: &[&str]) {
    let mut want: Vec<&str> = FAILURE_KEYS.iter().chain(own).copied().collect();
    want.sort_unstable();
    let mut keys: Vec<&str> = said
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, want, "{said}");
    assert_eq!(said["ok"], false, "{said}");
}

/// What `smix <args> --runner-port <port> --json` exited with, and the one
/// object on its stdout.
fn asked(m: &std::path::Path, args: &[&str], port: u16) -> (Option<i32>, Value) {
    let port = port.to_string();
    let mut line = args.to_vec();
    line.extend(["--runner-port", &port, "--json"]);
    let out = smix(m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    let what = format!("smix {}", line.join(" "));
    // `object` reads the whole of stdout as one value: two objects fail it
    (out.status.code(), object(&out, &what))
}

fn row(identifier: &str) -> Value {
    json!({
        "rawType": "android.widget.TextView", "identifier": identifier,
        "bounds": { "x": 0, "y": 1000, "w": 1080, "h": 200 },
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
    })
}

#[test]
fn a_wait_that_ran_out_is_one_failure_with_what_it_read_in_it() {
    let m = machine("wait-ran-out");
    let mut walked = 0;
    // (the flag, the element waited for, `found` when the wait ran out, and
    // the command's own keys: an absence says how many looks were unread)
    let cases: [(&[&str], &str, bool, &[&str]); 2] = [
        (&[], "id:row_9", false, &["found", "waitedMs"]),
        (
            &["--absent"],
            "id:row_1",
            true,
            &["found", "waitedMs", "unreadLooks"],
        ),
    ];
    for (flag, selector, found, own) in cases {
        let (port, _) = android_runner(&[("/tree", android_screen(json!([row("row_1")])))]);
        let mut args = vec!["wait-for", selector, "--timeout-ms", "300"];
        args.extend(flag);
        args.extend(["--platform", "android"]);
        let (code, said) = asked(&m, &args, port);
        assert_eq!(code, Some(1), "{said}");
        is_a_failure_with(&said, own);
        assert_eq!(said["verb"], "wait-for", "{said}");
        assert_eq!(said["cause"], "unknown", "{said}");
        assert_eq!(said["code"], "TIMEOUT", "{said}");
        assert_eq!(said["found"], found, "{said}");
        assert!(
            said["waitedMs"].as_u64().is_some_and(|ms| ms >= 300),
            "{said}"
        );
        let message = said["message"].as_str().expect("a sentence");
        assert!(message.contains(selector), "what was typed is kept: {said}");
        walked += 1;
    }
    assert_eq!(walked, 2);

    // a wait that ended as asked is an answer, as it was
    let (port, _) = android_runner(&[("/tree", android_screen(json!([row("row_1")])))]);
    let args = [
        "wait-for",
        "id:row_1",
        "--timeout-ms",
        "300",
        "--platform",
        "android",
    ];
    let (code, said) = asked(&m, &args, port);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["found"], true, "{said}");
    assert!(said.get("cause").is_none(), "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// An iOS tree as `/tree` gives it, holding one button named `identifier`.
fn ios_tree(identifier: &str) -> Value {
    json!({
        "rawType": "application", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0 },
        "children": [{
            "rawType": "button", "role": "button", "identifier": identifier,
            "label": "Go", "enabled": true, "selected": false, "hasFocus": false,
            "visible": true,
            "bounds": { "x": 20.0, "y": 100.0, "w": 360.0, "h": 40.0 }, "children": []
        }]
    })
}

fn serving(tree: &Value) -> u16 {
    runner(
        &[("/tree", Answer::new("200 OK", tree.to_string()))],
        absent(),
    )
    .0
}

#[test]
fn a_search_that_found_nothing_is_an_answer_with_an_empty_list() {
    let m = machine("suggest-nothing");
    let port = serving(&ios_tree("btn_go"));
    let line = [
        "authoring",
        "suggest",
        "no_such_thing_here",
        "--runner-port",
        &port.to_string(),
        "--json",
    ];
    let out = smix(&m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "authoring suggest");
    assert_eq!(said, json!({ "ok": true, "suggestions": [] }));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("no candidates found for `no_such_thing_here`"),
        "the line a person reads is kept: {stderr}"
    );

    // one that found something answers the same way
    let (code, said) = asked(
        &m,
        &["authoring", "suggest", "btn_go"],
        serving(&ios_tree("btn_go")),
    );
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(said["ok"], true, "{said}");
    let found = said["suggestions"].as_array().expect("a list").len();
    assert!(found > 0, "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn a_tree_that_differs_from_its_baseline_is_a_failure_of_the_app_s() {
    let m = machine("tree-differs");
    let baseline = m.join("baseline.json");
    std::fs::write(&baseline, ios_tree("btn_go").to_string()).expect("write a baseline");
    let baseline = baseline.to_str().expect("a UTF-8 path");

    let args = ["authoring", "diff-tree", baseline];
    let (code, said) = asked(&m, &args, serving(&ios_tree("btn_stop")));
    assert_eq!(code, Some(1), "{said}");
    is_a_failure_with(&said, &["differences"]);
    assert_eq!(said["verb"], "authoring diff-tree", "{said}");
    // what a failed assertVisible and a screenshot that does not match carry
    assert_eq!(said["cause"], "app", "{said}");
    assert_eq!(said["code"], "ASSERTION_FAILED", "{said}");
    let kinds: Vec<&str> = said["differences"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|d| d["kind"].as_str().expect("a kind"))
        .collect();
    assert_eq!(kinds, ["missing", "extra"], "{said}");
    let message = said["message"].as_str().expect("a sentence");
    assert!(message.contains(baseline), "what was typed is kept: {said}");

    let (code, said) = asked(&m, &args, serving(&ios_tree("btn_go")));
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(said, json!({ "ok": true, "differences": [] }));
    std::fs::remove_dir_all(&m).unwrap();
}

/// A stand-in `ssh`: every node passes the readiness check; the node at
/// host `lost` is not reached, and any other prints `leaf` and exits `exit`.
pub(super) fn ssh(host: &Host, leaf: &Value, exit: u8) {
    let bin = host.dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("the temp dir is writable");
    executable(
        &bin.join("ssh"),
        &format!(
            "#!/bin/sh\n\
             case \"$3 $4\" in\n\
             *'test -f'*) exit 0;;\n\
             lost*) exit 255;;\n\
             *) echo '{leaf}'; exit {exit};;\n\
             esac\n"
        ),
    );
}

pub(super) const ROSTER: &str = "\
nodes:
  - name: near
    host: near
    repo: /repo
    devices: [{ device: sim-1, platform: ios }]
  - name: far
    host: lost
    repo: /repo
    devices: [{ device: sim-2, platform: ios }]
";

pub(super) fn run_on_nodes(host: &Host, roster: &str) -> std::process::Output {
    for flow in ["a.yaml", "b.yaml"] {
        std::fs::write(host.at(flow), "appId: com.example.app\n---\n- launchApp\n")
            .expect("write a flow");
    }
    std::fs::write(host.at("nodes.yaml"), roster).expect("write a roster");
    host.run(&["run", "a.yaml", "b.yaml", "--nodes", "nodes.yaml", "--json"])
}

#[test]
fn a_run_over_several_machines_names_each_node_s_cause_and_its_own() {
    let unstarted = json!({
        "ok": false, "flow": "a.yaml", "runOutcome": "failure",
        "cause": "flow", "error": "parse a.yaml: not a flow"
    });
    let host = Host::new("two-nodes");
    ssh(&host, &unstarted, 4);
    let out = run_on_nodes(&host, ROSTER);
    assert_eq!(out.status.code(), Some(255), "{}", text(&out));
    let said = object(&out, "run --nodes");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["aggregateExit"], 255, "{said}");
    let nodes = said["nodes"].as_array().expect("a list of nodes");
    let read: Vec<(&Value, &Value, &Value)> = nodes
        .iter()
        .map(|n| (&n["node"], &n["exit"], &n["cause"]))
        .collect();
    assert_eq!(
        read,
        [
            (&json!("near"), &json!(4), &json!("flow")),
            (&json!("far"), &json!(255), &json!("host")),
        ],
        "{said}"
    );
    assert_eq!(nodes[0]["flows"], json!([unstarted]), "{said}");
    // the node the exit code came from
    assert_eq!(said["cause"], "host", "{said}");

    // every node reached: the batch's cause is the failed node's
    let out = run_on_nodes(&host, &ROSTER.replace("host: lost", "host: also-near"));
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    let said = object(&out, "run --nodes");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "flow", "{said}");

    // nothing failed: an answer, and nobody named
    let passed = json!({ "ok": true, "flow": "a.yaml", "runOutcome": "success" });
    ssh(&host, &passed, 0);
    let out = run_on_nodes(&host, &ROSTER.replace("host: lost", "host: also-near"));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "run --nodes");
    assert_eq!(said["ok"], true, "{said}");
    assert!(said.get("cause").is_none(), "{said}");
    let causes: Vec<&Value> = said["nodes"]
        .as_array()
        .expect("a list of nodes")
        .iter()
        .map(|n| &n["cause"])
        .collect();
    assert_eq!(causes, [&Value::Null, &Value::Null], "{said}");
}
