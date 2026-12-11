//! `run --nodes` over two machines, the second never reached: the merged
//! report has a node object for it that holds no flow, names whose failure
//! it is, and says why under the names a flow that reached no step uses.

use serde_json::{Value, json};

use super::a_check_that_does_not_hold_is_a_failure::{ROSTER, run_on_nodes, ssh};
use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;

/// The names of `node`, sorted.
fn names(node: &Value) -> Vec<&str> {
    let mut names: Vec<&str> = node
        .as_object()
        .expect("a node object")
        .keys()
        .map(String::as_str)
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn a_node_whose_flows_reached_no_step_says_so_as_a_flow_does() {
    let failed = json!({
        "ok": false, "flow": "a.yaml", "runOutcome": "failure",
        "cause": "app", "error": "a step failed"
    });
    let host = Host::new("node-no-step");
    ssh(&host, &failed, 3);
    let out = run_on_nodes(&host, ROSTER);
    assert_eq!(out.status.code(), Some(255), "{}", text(&out));
    let said = object(&out, "run --nodes");
    let nodes = said["nodes"].as_array().expect("a list of nodes");
    assert_eq!(nodes.len(), 2, "{said}");

    // the names a flow that reached no step answers under, read from it
    let unstarted = smix_adapter_maestro::unstarted_report(
        std::path::Path::new("a.yaml"),
        "why",
        smix_error::Cause::Host,
    );
    assert_eq!(unstarted["runOutcome"], "failure");
    assert_eq!(unstarted["error"], "why");

    let far = &nodes[1];
    assert_eq!(
        names(far),
        ["cause", "error", "exit", "flows", "node", "runOutcome"],
        "{said}"
    );
    assert_eq!(far["node"], "far", "{said}");
    assert_eq!(far["flows"], json!([]), "{said}");
    assert_eq!(far["cause"], "host", "{said}");
    assert_eq!(far["runOutcome"], unstarted["runOutcome"], "{said}");
    assert_eq!(
        far["error"], "ssh did not reach node 'far' (exit 255): none of its flows reached a step",
        "{said}"
    );

    // a node that failed and answered for its flow says nothing of the kind
    let near = &nodes[0];
    assert_eq!(names(near), ["cause", "exit", "flows", "node"], "{said}");
    assert_eq!(near["exit"], 3, "{said}");
    assert_eq!(near["flows"], json!([failed]), "{said}");
}

#[test]
fn a_node_that_exited_non_zero_and_printed_no_flow_says_so() {
    let host = Host::new("node-no-flow");
    ssh(&host, &json!(""), 1);
    // the stand-in prints an empty line for the leaf: no object at all
    let bin = host.dir.path().join("bin").join("ssh");
    let script = std::fs::read_to_string(&bin).expect("the stand-in ssh");
    std::fs::write(&bin, script.replace("echo '\"\"'", "echo")).expect("rewrite it");
    let out = run_on_nodes(&host, &ROSTER.replace("host: lost", "host: also-near"));
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "run --nodes");
    let nodes = said["nodes"].as_array().expect("a list of nodes");
    assert_eq!(nodes.len(), 2, "{said}");
    for (node, name) in nodes.iter().zip(["near", "far"]) {
        assert_eq!(node["flows"], json!([]), "{said}");
        assert_eq!(node["cause"], "unknown", "{said}");
        assert_eq!(node["runOutcome"], "failure", "{said}");
        assert_eq!(
            node["error"],
            format!(
                "node '{name}' exited 1 and answered for no flow: none of its flows reached a step"
            ),
            "{said}"
        );
    }
}
