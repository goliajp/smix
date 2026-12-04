use super::*;

#[test]
fn parses_the_documented_nodes_yaml_shape() {
    let nodes = parse_nodes(DOCUMENTED_NODES_YAML).unwrap();
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes[0].name, "mini");
    assert_eq!(nodes[0].host, "mini");
    assert_eq!(nodes[0].repo, "/Users/doracawl/workspace/goliajp/smix");
    assert_eq!(
        nodes[0].devices,
        vec![dev("sim-smix-001", NodePlatform::Ios)]
    );
    assert_eq!(nodes[1].name, "studio");
    assert_eq!(nodes[1].host, "studio.local");
    assert_eq!(nodes[1].repo, "/Users/doracawl/smix");
    assert_eq!(
        nodes[1].devices,
        vec![
            dev("sim-smix-002", NodePlatform::Ios),
            dev("sim-smix-android-01", NodePlatform::Android)
        ]
    );
}

#[test]
fn a_device_listed_without_a_platform_is_a_parse_error_naming_it() {
    // The node's smix reads a device's platform from its own
    // registry, and a device it has not registered has none. The
    // roster is the one place the scheduler can declare it.
    for entry in ["[sim-smix-001]", "[{ device: sim-smix-001 }]"] {
        let yaml = format!(
            "nodes:\n  - name: mini\n    host: mini\n    repo: /repo/mini\n    devices: {entry}\n"
        );
        let err = parse_nodes(&yaml).unwrap_err();
        assert!(
            matches!(&err, NodesError::DeviceWithoutPlatform { node, device }
                if node == "mini" && device == "sim-smix-001"),
            "{entry}: {err}"
        );
        let said = err.to_string();
        assert!(said.contains("platform: ios"), "{said}");
    }
}

#[test]
fn a_platform_that_is_neither_is_named() {
    let yaml = "nodes:\n  - name: mini\n    host: mini\n    repo: /repo/mini\n    devices: [{ device: s1, platform: tvos }]\n";
    let err = parse_nodes(yaml).unwrap_err();
    assert!(
        matches!(&err, NodesError::UnknownPlatform { node, device, got }
            if node == "mini" && device == "s1" && got == "tvos"),
        "{err}"
    );
}

#[test]
fn rejects_a_node_without_devices() {
    let yaml = "\
nodes:
  - name: mini
    host: mini
    repo: /Users/doracawl/workspace/goliajp/smix
    devices: []
";
    let err = parse_nodes(yaml).unwrap_err();
    assert!(matches!(&err, NodesError::EmptyDevices { node } if node == "mini"));
    assert!(err.to_string().contains("mini"));
}

#[test]
fn a_slot_runs_on_the_port_its_roster_names() {
    let mut node = NodeSpec {
        name: "mini".to_string(),
        host: "mini".to_string(),
        repo: "/Users/doracawl/workspace/goliajp/smix".to_string(),
        devices: vec![dev("sim-smix-001", NodePlatform::Ios)],
        runner_port: Some(40123),
    };
    let given = vec![shell_quote("--debug-output"), shell_quote("d")];
    assert_eq!(
        slot_passthrough(&node, &given),
        vec![
            "'--debug-output'".to_string(),
            "'d'".to_string(),
            "'--runner-port'".to_string(),
            "'40123'".to_string(),
        ]
    );
    node.runner_port = None;
    assert_eq!(slot_passthrough(&node, &given), given);
}

#[test]
fn parses_an_optional_per_node_runner_port() {
    let yaml = "\
nodes:
  - name: studio
    host: localhost
    repo: /repo/studio
    devices: [{ device: sim-1, platform: ios }]
    runnerPort: 22097
  - name: mini
    host: mini
    repo: /repo/mini
    devices: [{ device: sim-2, platform: android }]
";
    let nodes = parse_nodes(yaml).unwrap();
    assert_eq!(nodes[0].runner_port, Some(22097));
    assert_eq!(nodes[1].runner_port, None);
}

#[test]
fn slots_flatten_nodes_in_listing_order() {
    let nodes = roster(&[("a", &["a1", "a2"]), ("b", &["b1"])]);
    assert_eq!(
        expand_slots(&nodes),
        vec![
            (0, dev("a1", NodePlatform::Ios)),
            (0, dev("a2", NodePlatform::Ios)),
            (1, dev("b1", NodePlatform::Ios))
        ]
    );
}

#[test]
fn rejects_duplicate_node_names() {
    let yaml = "\
nodes:
  - name: mini
    host: mini-a
    repo: /a
    devices: [{ device: sim-1, platform: ios }]
  - name: mini
    host: mini-b
    repo: /b
    devices: [{ device: sim-2, platform: ios }]
";
    let err = parse_nodes(yaml).unwrap_err();
    assert!(matches!(&err, NodesError::DuplicateName { name } if name == "mini"));
}
