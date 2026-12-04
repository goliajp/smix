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

/// ssh's own exit code for a transport failure (connection refused,
/// auth denied, host unreachable). Disjoint from smix's exit space
/// {0,1,2,3,4,5,6,130,143}, and the max of both, so the worst-of-nodes
/// aggregate is fail-safe: transport loss always wins.
pub const SSH_TRANSPORT_EXIT: u8 = 255;

#[must_use]
pub fn is_transport_failure(code: u8) -> bool {
    code == SSH_TRANSPORT_EXIT
}

/// POSIX single-quote escaping. Always quotes — bare-safe input too —
/// so the remote command has one deterministic shape.
#[must_use]
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The tokens a node's slot passes to its remote smix: the caller's
/// (already shell-quoted), then `--runner-port` when the roster names one.
///
/// One place, so the ignored e2e tests drive a node on the port its roster
/// says, as `smix run --nodes` does — not on one handed to them separately.
pub fn slot_passthrough(node: &NodeSpec, passthrough: &[String]) -> Vec<String> {
    let mut out = passthrough.to_vec();
    if let Some(port) = node.runner_port {
        out.push(shell_quote("--runner-port"));
        out.push(shell_quote(&port.to_string()));
    }
    out
}

/// Build the argv for `ssh` (the `"ssh"` word itself excluded, the same
/// convention as `child_argv` excluding the exe — spawning is C3's leg):
/// batch-mode options, the node's host, and one remote command string.
///
/// The remote command is `parallel::child_argv` verbatim — the smix-side
/// argv is composed in one place, federation only wraps the SSH skin —
/// with the data tokens (flows, device ref) shell-quoted, prefixed by a
/// `cd` into the node's repo, and `--format json` appended
/// unconditionally: the merge loop reads the remote stdout as JSON
/// lines, and the single-machine passthrough never carries `--format`.
/// The device ref is forwarded verbatim, and its platform as
/// `--platform` right after it: the node's smix does not guess one.
#[must_use]
pub fn remote_argv(
    node: &NodeSpec,
    flows: &[String],
    device: &NodeDevice,
    passthrough: &[String],
) -> Vec<String> {
    let quoted_flows: Vec<String> = flows.iter().map(|f| shell_quote(f)).collect();
    let mut with_platform = vec![
        shell_quote("--platform"),
        shell_quote(device.platform.as_str()),
    ];
    with_platform.extend(passthrough.iter().cloned());
    let smix_argv = crate::parallel::child_argv(
        &quoted_flows,
        &shell_quote(&device.device_ref),
        &with_platform,
    );
    let remote = format!(
        "cd {} && target/release/smix {} --format json",
        shell_quote(&node.repo),
        smix_argv.join(" ")
    );
    vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        node.host.clone(),
        remote,
    ]
}

/// The freshness stamp, touched after a successful `cargo build` on the
/// node. `target/` is excluded from the source rsync, so a sync can
/// never forge freshness — only a real rebuild lays the stamp.
pub const FED_BUILD_STAMP: &str = "target/.smix-fed-stamp";

/// One flow's report line from a remote `--format json` stdout. `raw`
/// keeps the whole line as parsed — the C4 merge layer consumes it;
/// C3 does not reshape it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowReport {
    pub flow: String,
    pub outcome: String,
    pub raw: serde_json::Value,
}

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("remote stdout line is not JSON (protocol violation): {line}")]
    NotJson { line: String },
    #[error("remote report line is missing '{field}': {line}")]
    MissingField { field: &'static str, line: String },
}

/// Parse a remote `--format json` stdout into per-flow reports. The
/// remote stdout is a trust boundary: under `--format json` it must
/// carry only JSON lines (noise is stderr's — verified on the wire),
/// so any non-JSON line is a protocol violation surfaced as an error,
/// never skipped. Blank lines between reports are not violations.
pub fn parse_report_lines(stdout: &str) -> Result<Vec<FlowReport>, ReportError> {
    let mut reports = Vec::new();
    for line in stdout.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let raw: serde_json::Value =
            serde_json::from_str(line).map_err(|_| ReportError::NotJson {
                line: line.to_string(),
            })?;
        let field = |name: &'static str| -> Result<String, ReportError> {
            raw.get(name)
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .ok_or(ReportError::MissingField {
                    field: name,
                    line: line.to_string(),
                })
        };
        let flow = field("flow")?;
        let outcome = field("runOutcome")?;
        reports.push(FlowReport { flow, outcome, raw });
    }
    Ok(reports)
}

/// Build the argv for the readiness gate — a read-only probe (repair,
/// i.e. rebuilding, is the sync script's job, never the gate's). Same
/// ssh conventions as `remote_argv`: no `"ssh"` word, batch mode, one
/// quoted remote command. The order is fail-safe: a missing stamp
/// fails `test -f` before anything else, so "never rebuilt" reads as
/// stale, not fresh.
#[must_use]
pub fn readiness_argv(node: &NodeSpec) -> Vec<String> {
    let remote = format!(
        "cd {} && test -f {FED_BUILD_STAMP} && test -x target/release/smix && \
         [ -z \"$(find crates -name '*.rs' -newer {FED_BUILD_STAMP})\" ]",
        shell_quote(&node.repo),
    );
    vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        node.host.clone(),
        remote,
    ]
}

/// A remote command's full result: exit code plus both streams,
/// captured whole. SSH keeps the remote stdout/stderr split intact
/// on the wire, and federation depends on that — stdout is the JSON
/// report channel, stderr the noise channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteOutput {
    pub exit: u8,
    pub stdout: String,
    pub stderr: String,
}

/// Spawn `ssh` with the given argv and capture everything. No retry,
/// no timeout here — ssh's own transport failures surface as the 255
/// sentinel and win the worst-of-nodes aggregate; wrapping them would
/// hide exactly the signal the merge loop needs. A signal-killed ssh
/// has no exit code and maps to 1, the same shape `run_parallel` uses.
pub fn run_ssh(argv: &[String]) -> std::io::Result<RemoteOutput> {
    capture(std::process::Command::new("ssh").args(argv))
}

fn capture(cmd: &mut std::process::Command) -> std::io::Result<RemoteOutput> {
    let out = cmd.output()?;
    Ok(RemoteOutput {
        exit: out.status.code().map_or(1, |c| c.clamp(0, 255) as u8),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// Where a federation run's `--debug-output` artifacts land on each
/// node, relative to the node's repo (bare-safe: it rides the remote
/// argv passthrough verbatim, unquoted).
pub const FED_ARTIFACT_DIR: &str = ".smix/fed-artifacts";

/// Build the argv for the artifact-recovery `rsync` (the `"rsync"` word
/// itself excluded, the same convention as `readiness_argv`): archive
/// pull of the node's remote artifact dir into a per-node local subdir.
/// Trailing slashes on both sides give directory-content semantics; the
/// local side is keyed by the node name, so same-basename artifacts
/// from different nodes never collide — the wrapper layer solves the
/// collision, the bundle content stays untouched.
#[must_use]
pub fn artifact_pull_argv(node: &NodeSpec, remote_dir: &str, local_dir: &str) -> Vec<String> {
    vec![
        "-a".to_string(),
        format!(
            "{}:{}",
            node.host,
            shell_quote(&format!("{}/{}/", node.repo, remote_dir))
        ),
        format!("{}/{}/", local_dir, node.name),
    ]
}

/// Spawn `rsync` with the given argv and capture everything — the same
/// shape as `run_ssh`: no retry, no timeout, a transfer failure
/// surfaces as its own non-zero exit.
///
/// The remote path in the argv is already quoted for the remote shell.
/// rsync 3.2.4 and later escape remote arguments themselves unless
/// `RSYNC_OLD_ARGS` is set, which turns those quotes into literal
/// characters of the path; openrsync ignores the variable and always
/// hands the path to the remote shell.
pub fn run_rsync(argv: &[String]) -> std::io::Result<RemoteOutput> {
    capture(
        std::process::Command::new("rsync")
            .args(argv)
            .env("RSYNC_OLD_ARGS", "1"),
    )
}

/// One slot's raw outcome from the fan-out: which node it ran on
/// (roster index), the ssh exit, and the captured stdout — the input
/// `fold_slot_results` groups back into per-node results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotResult {
    pub node: usize,
    pub exit: u8,
    pub stdout: String,
}

/// One node's complete outcome: its exit code and the per-flow reports
/// parsed off its stdout. A transport-lost node (exit 255) has no
/// usable stdout and carries an empty `reports`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeResult {
    pub name: String,
    pub exit: u8,
    pub reports: Vec<FlowReport>,
}

/// One node inside the merged CI report: a pure wrapper around the
/// node's report-line leaves, which stay verbatim `serde_json::Value`s.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MergedNode {
    pub node: String,
    pub exit: u8,
    pub flows: Vec<serde_json::Value>,
}

/// The merged CI report for a federation batch: every node's leaves
/// wrapped under its name/exit, plus the worst-of-nodes aggregate.
/// Serialization is plain `serde_json::to_string` — one JSON document
/// is the CI consumption surface, no bespoke emitter.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergedReport {
    pub nodes: Vec<MergedNode>,
    pub aggregate_exit: u8,
}

/// Fold the fan-out's slot results back into per-node results, in
/// roster order. A node's exit is `parallel::aggregate_exit` over its
/// slots' exits — the one worst-of semantic, reused verbatim — and its
/// reports are the slots' parsed report lines concatenated in slot
/// order. A transport-lost slot (exit 255) has no report channel on
/// stdout and is skipped without parsing; a healthy slot's parse error
/// is a protocol violation surfaced as-is, never swallowed. Pure — the
/// direct upstream of `merge_reports`.
pub fn fold_slot_results(
    nodes: &[NodeSpec],
    slots: &[SlotResult],
) -> Result<Vec<NodeResult>, ReportError> {
    nodes
        .iter()
        .enumerate()
        .map(|(index, spec)| {
            let mut exits = Vec::new();
            let mut reports = Vec::new();
            for slot in slots.iter().filter(|s| s.node == index) {
                exits.push(slot.exit);
                if !is_transport_failure(slot.exit) {
                    reports.extend(parse_report_lines(&slot.stdout)?);
                }
            }
            Ok(NodeResult {
                name: spec.name.clone(),
                exit: crate::parallel::aggregate_exit(&exits),
                reports,
            })
        })
        .collect()
}

/// Merge per-node results into one report. The aggregate is
/// `parallel::aggregate_exit` verbatim — one worst-of semantic,
/// maintained in one place; the 255 transport sentinel wins by max.
/// The flow leaves are the remote report lines untouched.
#[must_use]
pub fn merge_reports(results: &[NodeResult]) -> MergedReport {
    let exits: Vec<u8> = results.iter().map(|r| r.exit).collect();
    MergedReport {
        nodes: results
            .iter()
            .map(|r| MergedNode {
                node: r.name.clone(),
                exit: r.exit,
                flows: r.reports.iter().map(|f| f.raw.clone()).collect(),
            })
            .collect(),
        aggregate_exit: crate::parallel::aggregate_exit(&exits),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FederationRunError {
    #[error("node '{node}' failed the readiness gate (stale or unreachable): {stderr}")]
    Gate { node: String, stderr: String },
    #[error("spawning ssh for node '{node}': {source}")]
    Spawn {
        node: String,
        source: std::io::Error,
    },
    #[error(transparent)]
    Report(#[from] ReportError),
    #[error("artifact rsync for node '{node}' failed (exit {exit}): {stderr}")]
    ArtifactPull {
        node: String,
        exit: u8,
        stderr: String,
    },
}

/// The whole federation lane behind `smix run --nodes`: per-node
/// readiness gate (all pass before anything fans out), concurrent
/// spawn-all-then-join ssh fan-out over the slot assignments (the
/// `run_parallel` shape: stdout piped as the report channel, stderr
/// inherited so remote progress stays visible), slot results folded
/// per node, optional per-node artifact recovery (before the merged
/// report is printed — a failed pull fails the run, no half-success),
/// then the merged report.
///
/// `passthrough` tokens must already be shell-quoted by the caller —
/// they ride the remote command string verbatim; the per-node
/// `--runner-port` tokens added here are quoted the same way.
pub fn run_federation(
    nodes: &[NodeSpec],
    assignments: &[SlotAssignment],
    flows: &[String],
    passthrough: &[String],
    pull_to: Option<&std::path::Path>,
) -> Result<MergedReport, FederationRunError> {
    for node in nodes {
        let gate = run_ssh(&readiness_argv(node)).map_err(|e| FederationRunError::Spawn {
            node: node.name.clone(),
            source: e,
        })?;
        if gate.exit != 0 {
            return Err(FederationRunError::Gate {
                node: node.name.clone(),
                stderr: gate.stderr,
            });
        }
    }

    let mut running = Vec::new();
    for assignment in assignments {
        if assignment.flows.is_empty() {
            continue;
        }
        let node = &nodes[assignment.node];
        let slot_flows: Vec<String> = assignment.flows.iter().map(|&i| flows[i].clone()).collect();
        let argv = remote_argv(
            node,
            &slot_flows,
            &assignment.device,
            &slot_passthrough(node, passthrough),
        );
        let child = std::process::Command::new("ssh")
            .args(&argv)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| FederationRunError::Spawn {
                node: node.name.clone(),
                source: e,
            })?;
        running.push((assignment, child));
    }

    let mut slot_results = Vec::new();
    for (assignment, child) in running {
        let node = &nodes[assignment.node];
        let out = child
            .wait_with_output()
            .map_err(|e| FederationRunError::Spawn {
                node: node.name.clone(),
                source: e,
            })?;
        let exit = out.status.code().map_or(1, |c| c.clamp(0, 255) as u8);
        let note = if is_transport_failure(exit) {
            " (ssh transport failure)"
        } else {
            ""
        };
        eprintln!(
            "smix run --nodes: node {} device {} exited {exit}{note}",
            node.name, assignment.device.device_ref
        );
        slot_results.push(SlotResult {
            node: assignment.node,
            exit,
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        });
    }

    let results = fold_slot_results(nodes, &slot_results)?;

    if let Some(local_dir) = pull_to {
        let local = local_dir.display().to_string();
        for node in nodes {
            let pull =
                run_rsync(&artifact_pull_argv(node, FED_ARTIFACT_DIR, &local)).map_err(|e| {
                    FederationRunError::Spawn {
                        node: node.name.clone(),
                        source: e,
                    }
                })?;
            if pull.exit != 0 {
                return Err(FederationRunError::ArtifactPull {
                    node: node.name.clone(),
                    exit: pull.exit,
                    stderr: pull.stderr,
                });
            }
        }
    }

    Ok(merge_reports(&results))
}

#[cfg(test)]
mod tests;
