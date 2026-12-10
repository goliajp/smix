use super::*;

mod dispatch;
mod junit;
mod merge;
mod parse;

const DOCUMENTED_NODES_YAML: &str = "\
nodes:
  - name: mini
    host: mini
    repo: /Users/doracawl/workspace/goliajp/smix
    devices:
      - { device: sim-smix-001, platform: ios }
  - name: studio
    host: studio.local
    repo: /Users/doracawl/smix
    devices:
      - { device: sim-smix-002, platform: ios }
      - { device: sim-smix-android-01, platform: android }
";

fn dev(device_ref: &str, platform: NodePlatform) -> NodeDevice {
    NodeDevice {
        device_ref: device_ref.to_string(),
        platform,
    }
}

fn roster(specs: &[(&str, &[&str])]) -> Vec<NodeSpec> {
    specs
        .iter()
        .map(|(name, devices)| NodeSpec {
            name: (*name).to_string(),
            host: (*name).to_string(),
            repo: format!("/repo/{name}"),
            devices: devices.iter().map(|d| dev(d, NodePlatform::Ios)).collect(),
            runner_port: None,
        })
        .collect()
}
