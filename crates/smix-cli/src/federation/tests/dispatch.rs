use super::*;

#[test]
fn flows_round_robin_over_all_slots_across_nodes() {
    let nodes = roster(&[("a", &["a1", "a2"]), ("b", &["b1"])]);
    let slots = expand_slots(&nodes);
    let assignments = assign_flows(5, &slots);
    assert_eq!(
        assignments,
        vec![
            SlotAssignment {
                node: 0,
                device: dev("a1", NodePlatform::Ios),
                flows: vec![0, 3]
            },
            SlotAssignment {
                node: 0,
                device: dev("a2", NodePlatform::Ios),
                flows: vec![1, 4]
            },
            SlotAssignment {
                node: 1,
                device: dev("b1", NodePlatform::Ios),
                flows: vec![2]
            },
        ]
    );
    // Verbatim reuse of the single-machine round-robin: the flow
    // buckets are exactly shard_flows(5, 3).
    let buckets: Vec<Vec<usize>> = assignments.into_iter().map(|a| a.flows).collect();
    assert_eq!(buckets, crate::parallel::shard_flows(5, 3));
}

#[test]
fn single_node_single_device_degenerates_to_the_sequential_order() {
    let nodes = roster(&[("a", &["a1"])]);
    let assignments = assign_flows(3, &expand_slots(&nodes));
    assert_eq!(
        assignments,
        vec![SlotAssignment {
            node: 0,
            device: dev("a1", NodePlatform::Ios),
            flows: vec![0, 1, 2]
        }]
    );
}

#[test]
fn remote_argv_wraps_child_argv_in_ssh_with_explicit_json_format() {
    let node = NodeSpec {
        name: "mini".to_string(),
        host: "mini".to_string(),
        repo: "/Users/doracawl/workspace/goliajp/smix".to_string(),
        devices: vec![dev("sim-smix-001", NodePlatform::Ios)],
        runner_port: None,
    };
    let argv = remote_argv(
        &node,
        &["a.yaml".to_string()],
        &node.devices[0],
        &["--no-launch".to_string()],
    );
    assert_eq!(
        argv,
        vec![
            "-o".to_string(),
            "BatchMode=yes".to_string(),
            "mini".to_string(),
            "cd '/Users/doracawl/workspace/goliajp/smix' && target/release/smix \
                 run 'a.yaml' --device 'sim-smix-001' '--platform' 'ios' --no-launch --format json"
                .to_string(),
        ]
    );
    let remote = &argv[3];
    assert!(remote.contains("--format json"));
    assert!(!remote.contains("--parallel"));
    assert!(!remote.contains("--also-device"));
}

#[test]
fn an_android_device_is_dispatched_with_its_platform() {
    let node = NodeSpec {
        name: "mini".to_string(),
        host: "mini".to_string(),
        repo: "/Users/me/smix".to_string(),
        devices: vec![dev("emulator-5554", NodePlatform::Android)],
        runner_port: None,
    };
    let argv = remote_argv(&node, &["a.yaml".to_string()], &node.devices[0], &[]);
    assert!(
        argv[3].contains("--device 'emulator-5554' '--platform' 'android'"),
        "{}",
        argv[3]
    );
}

#[test]
fn shell_quoting_survives_spaces_and_single_quotes() {
    assert_eq!(shell_quote("flows/a b.yaml"), "'flows/a b.yaml'");
    assert_eq!(shell_quote("it's"), "'it'\\''s'");
    assert_eq!(shell_quote(""), "''");
    // Bare-safe input is quoted too — one deterministic shape, no
    // "does this need quoting" branch.
    assert_eq!(shell_quote("a.yaml"), "'a.yaml'");
}

#[test]
fn transport_failure_255_wins_the_aggregate() {
    assert!(is_transport_failure(SSH_TRANSPORT_EXIT));
    for smix_code in [0u8, 1, 2, 3, 4, 5, 6, 130, 143] {
        assert!(!is_transport_failure(smix_code));
    }
    // Worst-of-nodes is the same aggregate the single-machine batch
    // uses; 255 sits above every smix code, so transport loss can
    // never be masked by a flow failure.
    assert_eq!(crate::parallel::aggregate_exit(&[0, 255, 2]), 255);
}

#[test]
fn parses_one_report_line_per_flow() {
    let stdout = concat!(
        r#"{"flow":"scripts/release/stress-corpus/launch-and-capture.yaml","runOutcome":"success","warnings":[],"steps":[]}"#,
        "\n",
        r#"{"flow":"scripts/release/stress-corpus/screenshot-twice.yaml","runOutcome":"failure","failure":{"code":"NotVisible","message":"no match","selector":null,"suggestions":[],"visibleCount":3}}"#,
        "\n",
    );
    let reports = parse_report_lines(stdout).unwrap();
    assert_eq!(reports.len(), 2);
    assert_eq!(
        reports[0].flow,
        "scripts/release/stress-corpus/launch-and-capture.yaml"
    );
    assert_eq!(reports[0].outcome, "success");
    assert_eq!(
        reports[1].flow,
        "scripts/release/stress-corpus/screenshot-twice.yaml"
    );
    assert_eq!(reports[1].outcome, "failure");
    assert_eq!(reports[1].raw["failure"]["code"], "NotVisible");
}

#[test]
fn rejects_a_non_json_stdout_line() {
    let stdout = concat!(
        r#"{"flow":"a.yaml","runOutcome":"success","warnings":[],"steps":[]}"#,
        "\n\n",
        "kevy: AOF 3 entries replayed\n",
    );
    let err = parse_report_lines(stdout).unwrap_err();
    assert!(
        matches!(&err, ReportError::NotJson { line } if line == "kevy: AOF 3 entries replayed")
    );
    assert!(err.to_string().contains("kevy: AOF 3 entries replayed"));
}

#[test]
fn readiness_argv_pins_the_gate_command() {
    let node = NodeSpec {
        name: "mini".to_string(),
        host: "mini".to_string(),
        repo: "/Users/doracawl/workspace/goliajp/smix".to_string(),
        devices: vec![dev("sim-smix-001", NodePlatform::Ios)],
        runner_port: None,
    };
    assert_eq!(
        readiness_argv(&node),
        vec![
            "-o".to_string(),
            "BatchMode=yes".to_string(),
            "mini".to_string(),
            "cd '/Users/doracawl/workspace/goliajp/smix' && \
                 test -f target/.smix-fed-stamp && \
                 test -x target/release/smix && \
                 [ -z \"$(find crates -name '*.rs' -newer target/.smix-fed-stamp)\" ]"
                .to_string(),
        ]
    );
}

/// Single-node e2e over a live node: parse_nodes → expand_slots →
/// assign_flows → readiness gate → remote_argv → run_ssh → JSON
/// report lines. Driven by scripts/dev/
/// v2.12-c3-federation-single-node-e2e.sh, which owns the sync,
/// rebuild, device prep and teardown around it.
#[test]
#[ignore]
fn federation_e2e_single_node_runs_flows_on_mini() {
    let nodes_path = std::env::var("SMIX_FED_E2E_NODES")
        .expect("SMIX_FED_E2E_NODES unset — this test is driven by the C3 e2e script");
    let flows_env = std::env::var("SMIX_FED_E2E_FLOWS")
        .expect("SMIX_FED_E2E_FLOWS unset — this test is driven by the C3 e2e script");
    let flows: Vec<String> = flows_env.split(',').map(str::to_string).collect();
    assert!(!flows.is_empty());

    let yaml = std::fs::read_to_string(&nodes_path).unwrap();
    let nodes = parse_nodes(&yaml).unwrap();
    let slots = expand_slots(&nodes);
    assert_eq!(slots.len(), 1, "single-node e2e expects exactly one slot");
    let assignments = assign_flows(flows.len(), &slots);
    assert_eq!(assignments[0].flows, (0..flows.len()).collect::<Vec<_>>());
    let node = &nodes[assignments[0].node];
    let device = &assignments[0].device;

    let gate = run_ssh(&readiness_argv(node)).unwrap();
    assert_eq!(
        gate.exit, 0,
        "readiness gate failed — node is stale\nstderr: {}",
        gate.stderr
    );

    let out = run_ssh(&remote_argv(
        node,
        &flows,
        device,
        &slot_passthrough(node, &[]),
    ))
    .unwrap();
    assert!(
        !is_transport_failure(out.exit),
        "ssh transport failure\nstderr: {}",
        out.stderr
    );
    assert_eq!(out.exit, 0, "remote run failed\nstderr: {}", out.stderr);

    let reports = parse_report_lines(&out.stdout).unwrap();
    assert_eq!(reports.len(), flows.len());
    for (report, flow) in reports.iter().zip(&flows) {
        assert_eq!(&report.flow, flow);
        assert_eq!(
            report.outcome, "success",
            "flow {flow} failed: {}",
            report.raw
        );
    }
}

#[test]
fn artifact_pull_argv_pins_the_rsync_command() {
    let node = NodeSpec {
        name: "mini".to_string(),
        host: "mini".to_string(),
        repo: "/Users/doracawl/workspace/goliajp/smix".to_string(),
        devices: vec![dev("sim-smix-001", NodePlatform::Ios)],
        runner_port: None,
    };
    assert_eq!(
        artifact_pull_argv(&node, FED_ARTIFACT_DIR, "/tmp/pull"),
        vec![
            "-a".to_string(),
            "mini:'/Users/doracawl/workspace/goliajp/smix/.smix/fed-artifacts/'".to_string(),
            "/tmp/pull/mini/".to_string(),
        ]
    );
}

/// Two-node e2e over live nodes (studio via `ssh localhost` + mini):
/// parse_nodes → expand_slots → assign_flows → per-node readiness
/// gate → remote run with `--debug-output` passthrough → JSON report
/// lines → merge_reports → per-node artifact rsync recovery. Driven
/// by scripts/dev/v2.12-c4-federation-two-node-e2e.sh, which owns
/// the self-authorization, sync, rebuild, device prep and teardown
/// around it.
#[test]
#[ignore]
fn federation_e2e_two_nodes_merge_reports_and_recover_artifacts() {
    let nodes_path = std::env::var("SMIX_FED_E2E_NODES")
        .expect("SMIX_FED_E2E_NODES unset — this test is driven by the C4 e2e script");
    let flows_env = std::env::var("SMIX_FED_E2E_FLOWS")
        .expect("SMIX_FED_E2E_FLOWS unset — this test is driven by the C4 e2e script");
    let pull_dir = std::env::var("SMIX_FED_E2E_PULL_DIR")
        .expect("SMIX_FED_E2E_PULL_DIR unset — this test is driven by the C4 e2e script");
    let flows: Vec<String> = flows_env.split(',').map(str::to_string).collect();
    assert_eq!(flows.len(), 2, "two-node e2e expects exactly two flows");

    let yaml = std::fs::read_to_string(&nodes_path).unwrap();
    let nodes = parse_nodes(&yaml).unwrap();
    assert_eq!(nodes.len(), 2, "two-node e2e expects exactly two nodes");
    let slots = expand_slots(&nodes);
    assert_eq!(slots.len(), 2, "two-node e2e expects exactly two slots");
    let assignments = assign_flows(flows.len(), &slots);

    let mut results = Vec::new();
    for assignment in &assignments {
        assert_eq!(
            assignment.flows.len(),
            1,
            "each slot carries exactly one flow"
        );
        let node = &nodes[assignment.node];
        let node_flows: Vec<String> = assignment.flows.iter().map(|&i| flows[i].clone()).collect();

        let gate = run_ssh(&readiness_argv(node)).unwrap();
        assert_eq!(
            gate.exit, 0,
            "readiness gate failed on {} — node is stale\nstderr: {}",
            node.name, gate.stderr
        );

        let passthrough = slot_passthrough(
            node,
            &[shell_quote("--debug-output"), shell_quote(FED_ARTIFACT_DIR)],
        );
        let out = run_ssh(&remote_argv(
            node,
            &node_flows,
            &assignment.device,
            &passthrough,
        ))
        .unwrap();
        assert!(
            !is_transport_failure(out.exit),
            "ssh transport failure on {}\nstderr: {}",
            node.name,
            out.stderr
        );
        assert_eq!(
            out.exit, 0,
            "remote run failed on {}\nstderr: {}",
            node.name, out.stderr
        );

        let reports = parse_report_lines(&out.stdout).unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(&reports[0].flow, &node_flows[0]);
        assert_eq!(
            reports[0].outcome, "success",
            "flow {} failed on {}: {}",
            node_flows[0], node.name, reports[0].raw
        );
        results.push(NodeResult {
            name: node.name.clone(),
            exit: out.exit,
            reports,
        });
    }

    let merged = merge_reports(&results);
    assert_eq!(merged.nodes.len(), 2);
    assert_eq!(merged.aggregate_exit, 0);
    let doc = serde_json::to_string(&merged).unwrap();
    for node in &nodes {
        assert!(
            doc.contains(&node.name),
            "merged report is missing node {}",
            node.name
        );
    }

    for node in &nodes {
        let pull = run_rsync(&artifact_pull_argv(node, FED_ARTIFACT_DIR, &pull_dir)).unwrap();
        assert_eq!(
            pull.exit, 0,
            "artifact rsync failed for {}\nstderr: {}",
            node.name, pull.stderr
        );
        let summary = std::path::Path::new(&pull_dir)
            .join(&node.name)
            .join("run-summary.json");
        assert!(
            summary.is_file(),
            "recovered artifact missing: {}",
            summary.display()
        );
    }
}
