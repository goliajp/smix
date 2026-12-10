//! Federation scheduling core: shard flows across devices on remote
//! nodes, pure logic only (no ssh, no file IO — execution is C3+).
//!
//! The node roster lives in `.smix/nodes.yaml` (same direct-read shape
//! as `.smix/config.yaml`; discovery via `workspace_root` happens at the
//! consuming layer, not here). Nodes list simulators/emulators only —
//! the §9#1 invariant holds across machines (§9#1 was amended 2026-08-06
//! to allow physical devices under explicit registration; federation has
//! not been extended to them and still lists simulators/emulators only).
//! A device ref in the roster
//! is an alias/UDID for the *remote* node's registry; the scheduler
//! never resolves a remote ref locally, it forwards it verbatim.

use serde::Deserialize;

mod remote;
pub use remote::*;
mod merge;
pub use merge::*;
mod junit;
pub use junit::*;
mod unstarted;
pub use unstarted::NoFlowReachedAStep;

/// One remote node in the roster: how to reach it, where its smix repo
/// lives, and which of its devices the federation may use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeSpec {
    pub name: String,
    pub host: String,
    pub repo: String,
    pub devices: Vec<NodeDevice>,
    /// The node's runner port, forwarded to its slots as
    /// `--runner-port`. Per-node because ports are heterogeneous across
    /// machines — the local `--runner-port` flag cannot express them.
    /// Same spelling as the sim registry's per-sim field.
    pub runner_port: Option<u16>,
}

/// One device on a node, with the platform it is.
///
/// The node's smix reads a device's platform from its own registry, and
/// refuses one it has not registered rather than guess (a guess of iOS
/// is what once sent an Android flow's launchApp to simctl). The roster
/// is where the scheduler declares it: without it, every run on a device
/// the node had not registered was refused, and nothing here said so
/// (2026-09-25, v2.12-c3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeDevice {
    /// The device ref, forwarded verbatim to the node.
    pub device_ref: String,
    /// Forwarded as `--platform`.
    pub platform: NodePlatform,
}

/// The two platforms a roster device can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodePlatform {
    Ios,
    Android,
}

impl NodePlatform {
    /// The `--platform` value, and the roster spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
        }
    }

    fn from_roster(s: &str) -> Option<Self> {
        match s {
            "ios" => Some(Self::Ios),
            "android" => Some(Self::Android),
            _ => None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum NodesError {
    #[error("nodes yaml is malformed: {message}")]
    Malformed { message: String },
    #[error("nodes yaml lists no nodes")]
    Empty,
    #[error("node '{node}' lists no devices")]
    EmptyDevices { node: String },
    #[error("duplicate node name '{name}'")]
    DuplicateName { name: String },
    #[error(
        "node '{node}' lists device '{device}' without a platform — write it as \
         `{{ device: {device}, platform: ios }}` (or `platform: android`). The node's \
         smix reads a device's platform from its own registry and refuses one it has \
         not registered; the roster is where it is declared"
    )]
    DeviceWithoutPlatform { node: String, device: String },
    #[error("node '{node}' device '{device}' has platform '{got}' — it is ios or android")]
    UnknownPlatform {
        node: String,
        device: String,
        got: String,
    },
}

#[derive(Deserialize)]
struct NodesFile {
    nodes: Vec<RawNode>,
}

#[derive(Deserialize)]
struct RawNode {
    name: String,
    host: String,
    repo: String,
    devices: Vec<RawDevice>,
    #[serde(rename = "runnerPort", default)]
    runner_port: Option<u16>,
}

/// A device as written. The bare-string form is the roster shape before
/// 11.0; it is read so that it can be refused by name.
#[derive(Deserialize)]
#[serde(untagged)]
enum RawDevice {
    Bare(String),
    Entry(RawEntry),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    device: String,
    platform: Option<String>,
}

impl RawDevice {
    fn declared(self, node: &str) -> Result<NodeDevice, NodesError> {
        let (device, platform) = match self {
            Self::Bare(device) => (device, None),
            Self::Entry(e) => (e.device, e.platform),
        };
        let Some(got) = platform else {
            return Err(NodesError::DeviceWithoutPlatform {
                node: node.to_string(),
                device,
            });
        };
        let Some(platform) = NodePlatform::from_roster(&got) else {
            return Err(NodesError::UnknownPlatform {
                node: node.to_string(),
                device,
                got,
            });
        };
        Ok(NodeDevice {
            device_ref: device,
            platform,
        })
    }
}

/// Parse the `.smix/nodes.yaml` roster. Hand-written yaml is a trust
/// boundary, so the shape is validated here: a non-empty roster, every
/// node with at least one device and every device with its platform,
/// node names unique.
pub fn parse_nodes(yaml: &str) -> Result<Vec<NodeSpec>, NodesError> {
    let file: NodesFile = serde_norway::from_str(yaml).map_err(|e| NodesError::Malformed {
        message: e.to_string(),
    })?;
    if file.nodes.is_empty() {
        return Err(NodesError::Empty);
    }
    let mut seen = std::collections::HashSet::new();
    let mut nodes = Vec::with_capacity(file.nodes.len());
    for raw in file.nodes {
        if raw.devices.is_empty() {
            return Err(NodesError::EmptyDevices { node: raw.name });
        }
        if !seen.insert(raw.name.clone()) {
            return Err(NodesError::DuplicateName { name: raw.name });
        }
        let devices = raw
            .devices
            .into_iter()
            .map(|d| d.declared(&raw.name))
            .collect::<Result<Vec<_>, _>>()?;
        nodes.push(NodeSpec {
            name: raw.name,
            host: raw.host,
            repo: raw.repo,
            devices,
            runner_port: raw.runner_port,
        });
    }
    Ok(nodes)
}

/// Flatten the roster into device slots, in listing order: node 0's
/// devices first, then node 1's, and so on. A slot is `(node index,
/// device)` — the unit the round-robin assigns flows to.
#[must_use]
pub fn expand_slots(nodes: &[NodeSpec]) -> Vec<(usize, NodeDevice)> {
    nodes
        .iter()
        .enumerate()
        .flat_map(|(node, spec)| spec.devices.iter().map(move |d| (node, d.clone())))
        .collect()
}

/// One slot's share of the batch: which node, which device on that node,
/// and the flow indices it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotAssignment {
    pub node: usize,
    pub device: NodeDevice,
    pub flows: Vec<usize>,
}

/// Assign flows round-robin over all slots across all nodes. The flow
/// buckets are `parallel::shard_flows` verbatim — one round-robin
/// semantic, maintained in one place — zipped back onto the slots.
#[must_use]
pub fn assign_flows(flow_count: usize, slots: &[(usize, NodeDevice)]) -> Vec<SlotAssignment> {
    crate::parallel::shard_flows(flow_count, slots.len())
        .into_iter()
        .zip(slots.iter().cloned())
        .map(|(flows, (node, device))| SlotAssignment {
            node,
            device,
            flows,
        })
        .collect()
}

#[cfg(test)]
mod tests;
