use super::*;
use smix_error::Cause;

#[test]
fn merges_two_nodes_into_one_wrapped_report_pinning_the_json() {
    let leaf_a = r#"{"flow":"scripts/release/stress-corpus/launch-and-capture.yaml","runOutcome":"success","warnings":[],"steps":[]}"#;
    let leaf_b = r#"{"flow":"scripts/release/stress-corpus/screenshot-twice.yaml","runOutcome":"success","warnings":[],"steps":[]}"#;
    let results = vec![
        NodeResult {
            name: "a".to_string(),
            exit: 0,
            reports: parse_report_lines(leaf_a).unwrap(),
        },
        NodeResult {
            name: "b".to_string(),
            exit: 0,
            reports: parse_report_lines(leaf_b).unwrap(),
        },
    ];
    let merged = merge_reports(&results);
    // The wrapper carries node/exit/cause/flows + aggregateExit and nothing
    // else; the leaves are the report lines verbatim (serde_json's
    // Value serializes object keys alphabetically — the leaf content
    // is untouched, only that canonical key order applies).
    assert_eq!(
        serde_json::to_string(&merged).unwrap(),
        concat!(
            r#"{"nodes":["#,
            r#"{"node":"a","exit":0,"cause":null,"flows":[{"flow":"scripts/release/stress-corpus/launch-and-capture.yaml","runOutcome":"success","steps":[],"warnings":[]}]},"#,
            r#"{"node":"b","exit":0,"cause":null,"flows":[{"flow":"scripts/release/stress-corpus/screenshot-twice.yaml","runOutcome":"success","steps":[],"warnings":[]}]}"#,
            r#"],"aggregateExit":0}"#,
        )
    );
}

#[test]
fn transport_255_node_merges_empty_and_wins_the_aggregate() {
    let leaf = r#"{"flow":"a.yaml","runOutcome":"success","warnings":[],"steps":[]}"#;
    let results = vec![
        NodeResult {
            name: "a".to_string(),
            exit: 0,
            reports: parse_report_lines(leaf).unwrap(),
        },
        // Transport loss: ssh exited 255, its stdout is not a report
        // channel — the node merges in with no flows, never dropped.
        NodeResult {
            name: "b".to_string(),
            exit: SSH_TRANSPORT_EXIT,
            reports: vec![],
        },
    ];
    let merged = merge_reports(&results);
    assert_eq!(merged.nodes.len(), 2);
    assert_eq!(merged.nodes[1].node, "b");
    assert_eq!(merged.nodes[1].flows, Vec::<serde_json::Value>::new());
    assert_eq!(merged.aggregate_exit, 255);
    assert!(is_transport_failure(merged.aggregate_exit));
}

#[test]
fn a_node_with_all_failed_flows_keeps_failure_leaves_verbatim() {
    let stdout = concat!(
        r#"{"flow":"a.yaml","runOutcome":"failure","failure":{"code":"NotVisible","message":"no match","selector":null,"suggestions":[],"visibleCount":3}}"#,
        "\n",
        r#"{"flow":"b.yaml","runOutcome":"failure","failure":{"code":"Timeout","message":"gave up","selector":null,"suggestions":[],"visibleCount":0}}"#,
        "\n",
    );
    let results = vec![NodeResult {
        name: "mini".to_string(),
        exit: 3,
        reports: parse_report_lines(stdout).unwrap(),
    }];
    let merged = merge_reports(&results);
    assert_eq!(merged.nodes[0].flows.len(), 2);
    assert_eq!(merged.nodes[0].flows[0]["failure"]["code"], "NotVisible");
    assert_eq!(merged.nodes[0].flows[1]["failure"]["code"], "Timeout");
    assert_eq!(merged.aggregate_exit, 3);
}

#[test]
fn empty_inputs_merge_to_exit_zero() {
    // No nodes at all: the same empty-set semantic as aggregate_exit.
    let merged = merge_reports(&[]);
    assert_eq!(merged.nodes, Vec::<MergedNode>::new());
    assert_eq!(merged.aggregate_exit, 0);
    // A node that ran nothing (more slots than flows): flows stay
    // empty and the aggregate stays green.
    let merged = merge_reports(&[NodeResult {
        name: "idle".to_string(),
        exit: 0,
        reports: vec![],
    }]);
    assert_eq!(merged.nodes.len(), 1);
    assert_eq!(merged.nodes[0].flows, Vec::<serde_json::Value>::new());
    assert_eq!(merged.aggregate_exit, 0);
}

#[test]
fn fold_groups_slots_by_node_with_max_exit_and_concatenated_reports() {
    let nodes = roster(&[("a", &["a1", "a2"]), ("b", &["b1"])]);
    let leaf_ok = r#"{"flow":"a.yaml","runOutcome":"success","warnings":[],"steps":[]}"#;
    let leaf_fail = r#"{"flow":"b.yaml","runOutcome":"failure","failure":{"code":"NotVisible","message":"no match","selector":null,"suggestions":[],"visibleCount":3}}"#;
    let leaf_other = r#"{"flow":"c.yaml","runOutcome":"success","warnings":[],"steps":[]}"#;
    let slots = vec![
        SlotResult {
            node: 0,
            exit: 0,
            stdout: format!("{leaf_ok}\n"),
        },
        SlotResult {
            node: 0,
            exit: 3,
            stdout: format!("{leaf_fail}\n"),
        },
        SlotResult {
            node: 1,
            exit: 0,
            stdout: format!("{leaf_other}\n"),
        },
    ];
    let results = fold_slot_results(&nodes, &slots).unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].name, "a");
    assert_eq!(results[0].exit, 3);
    assert_eq!(results[0].reports.len(), 2);
    assert_eq!(results[0].reports[0].flow, "a.yaml");
    assert_eq!(results[0].reports[1].flow, "b.yaml");
    assert_eq!(results[1].name, "b");
    assert_eq!(results[1].exit, 0);
    assert_eq!(results[1].reports.len(), 1);
    assert_eq!(results[1].reports[0].flow, "c.yaml");
}

/// A slot whose flow never reached a step (a flow file that does not
/// parse, no runner answering) still answers for it, in the words the
/// run itself prints, and the other slots' reports are kept.
#[test]
fn a_slot_whose_flow_never_started_keeps_the_other_slots_reports() {
    let nodes = roster(&[("a", &["a1"]), ("b", &["b1"])]);
    let unstarted = serde_json::Value::Object(smix_adapter_maestro::unstarted_report(
        std::path::Path::new("broken.yaml"),
        "error: parse broken.yaml: not a flow",
        smix_error::Cause::Flow,
    ));
    let leaf_ok = r#"{"flow":"c.yaml","runOutcome":"success","warnings":[],"steps":[]}"#;
    let slots = vec![
        SlotResult {
            node: 0,
            exit: 4,
            stdout: format!("{unstarted}\n"),
        },
        SlotResult {
            node: 1,
            exit: 0,
            stdout: format!("{leaf_ok}\n"),
        },
    ];
    let results = fold_slot_results(&nodes, &slots)
        .unwrap_or_else(|e| panic!("one slot's unstarted flow lost every report: {e}"));
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].exit, 4);
    assert_eq!(results[0].reports.len(), 1);
    assert_eq!(results[0].reports[0].flow, "broken.yaml");
    assert_eq!(results[0].reports[0].outcome, "failure");
    assert_eq!(
        results[0].reports[0].raw["error"],
        "parse broken.yaml: not a flow"
    );
    assert_eq!(results[1].reports.len(), 1);
    assert_eq!(results[1].reports[0].flow, "c.yaml");
    assert_eq!(merge_reports(&results).aggregate_exit, 4);
}

#[test]
fn fold_keeps_a_transport_lost_slot_empty_without_parsing_its_stdout() {
    let nodes = roster(&[("a", &["a1"])]);
    let slots = vec![SlotResult {
        node: 0,
        exit: SSH_TRANSPORT_EXIT,
        stdout: "ssh: connect to host a port 22: Connection refused".to_string(),
    }];
    let results = fold_slot_results(&nodes, &slots).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].exit, SSH_TRANSPORT_EXIT);
    assert_eq!(results[0].reports, Vec::<FlowReport>::new());
}

#[test]
fn fold_surfaces_a_protocol_violation_from_a_healthy_slot() {
    let nodes = roster(&[("a", &["a1"])]);
    let slots = vec![SlotResult {
        node: 0,
        exit: 0,
        stdout: "kevy: AOF 3 entries replayed\n".to_string(),
    }];
    let err = fold_slot_results(&nodes, &slots).unwrap_err();
    assert!(
        matches!(&err, ReportError::NotJson { line } if line == "kevy: AOF 3 entries replayed")
    );
}

fn node(name: &str, exit: u8, leaves: &[serde_json::Value]) -> NodeResult {
    NodeResult {
        name: name.to_string(),
        exit,
        reports: leaves
            .iter()
            .map(|raw| FlowReport {
                flow: raw["flow"].as_str().expect("a flow").to_string(),
                outcome: raw["runOutcome"].as_str().expect("an outcome").to_string(),
                raw: raw.clone(),
            })
            .collect(),
    }
}

/// A node that did not exit 0 says whose failure it is, and the batch
/// says the cause of the node its exit code came from.
#[test]
fn each_node_names_a_cause_and_the_batch_the_one_its_exit_came_from() {
    use serde_json::json;
    let passed = json!({ "ok": true, "flow": "a.yaml", "runOutcome": "success" });
    let unstarted = json!({
        "ok": false, "flow": "b.yaml", "runOutcome": "failure",
        "cause": "flow", "error": "parse b.yaml: not a flow"
    });
    let in_a_step = json!({
        "ok": false, "flow": "c.yaml", "runOutcome": "failure",
        "failure": { "cause": "app", "code": "NotVisible" }
    });
    let unnamed = json!({ "ok": false, "flow": "d.yaml", "runOutcome": "failure" });
    let results = [
        node("clean", 0, std::slice::from_ref(&passed)),
        node(
            "step",
            1,
            &[passed.clone(), in_a_step.clone(), unstarted.clone()],
        ),
        node("lost", SSH_TRANSPORT_EXIT, &[]),
        node("parse", 4, &[unstarted.clone(), in_a_step.clone()]),
        node("unnamed", 1, std::slice::from_ref(&unnamed)),
        node("silent", 2, &[]),
    ];
    let merged = merge_reports(&results);
    let causes: Vec<Option<&str>> = merged
        .nodes
        .iter()
        .map(|n| n.cause.map(Cause::as_str))
        .collect();
    assert_eq!(
        causes,
        [
            None,
            Some("app"),
            Some("host"),
            Some("flow"),
            Some("unknown"),
            Some("unknown"),
        ]
    );
    // ssh's 255 is the worst exit, and the node it came from is the third
    assert_eq!(merged.aggregate_exit, SSH_TRANSPORT_EXIT);
    assert_eq!(merged.cause(), Some(Cause::Host));
    let said = serde_json::to_value(&merged).expect("a report serializes");
    assert_eq!(said["nodes"][0]["cause"], serde_json::Value::Null, "{said}");
    assert_eq!(said["nodes"][1]["cause"], "app", "{said}");

    // two nodes with the aggregate exit: the first in roster order
    let merged = merge_reports(&[results[4].clone(), results[1].clone(), results[0].clone()]);
    assert_eq!(merged.aggregate_exit, 1);
    assert_eq!(merged.cause(), Some(Cause::Unknown));
    let merged = merge_reports(&[results[0].clone(), results[1].clone(), results[4].clone()]);
    assert_eq!(merged.cause(), Some(Cause::App));

    // nothing failed: nobody is named
    let merged = merge_reports(&results[..1]);
    assert_eq!(merged.aggregate_exit, 0);
    assert_eq!(merged.cause(), None);
}
