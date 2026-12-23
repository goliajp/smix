use super::*;
use smix_error::Cause;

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
    /// Whose failure the node's exit is; `null` when it exited 0.
    pub cause: Option<Cause>,
    pub flows: Vec<serde_json::Value>,
    /// Present when the node failed and answered for no flow.
    #[serde(flatten)]
    pub no_flow: Option<NoFlowReachedAStep>,
}

/// Whose failure a node's exit is: nobody's at 0, otherwise
/// [`failed_node_cause`].
fn node_cause(result: &NodeResult) -> Option<Cause> {
    (result.exit != 0).then(|| failed_node_cause(result))
}

/// Whose failure the exit of a node that failed is: this machine's when
/// ssh did not reach the node, otherwise what its first failed flow says.
/// A flow that failed without naming a cause, or no flow, leaves it
/// unknown.
pub(super) fn failed_node_cause(result: &NodeResult) -> Cause {
    if is_transport_failure(result.exit) {
        return Cause::Host;
    }
    let said = result
        .reports
        .iter()
        .map(|report| &report.raw)
        .find(|leaf| leaf["ok"] == false)
        .and_then(|leaf| {
            let named = match &leaf["cause"] {
                serde_json::Value::Null => &leaf["failure"]["cause"],
                cause => cause,
            };
            Cause::ALL.iter().find(|c| named == c.as_str())
        });
    said.copied().unwrap_or_else(|| {
        crate::error::unjudged_cause(
            "a cause in the report the node gave for its first failed flow, or a report of a flow",
        )
    })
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

impl crate::outcome::Fields for MergedReport {}

impl MergedReport {
    /// Whose failure the batch's exit is: the cause of the first node, in
    /// roster order, that exited with the aggregate; `None` when it is 0.
    #[must_use]
    pub fn cause(&self) -> Option<Cause> {
        self.nodes
            .iter()
            .find(|node| node.exit == self.aggregate_exit)
            .and_then(|node| node.cause)
    }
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
                cause: node_cause(r),
                flows: r.reports.iter().map(|f| f.raw.clone()).collect(),
                no_flow: NoFlowReachedAStep::of(r),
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
    passthrough: (&[String], &crate::values_ahead::Sent),
    pull_to: Option<&std::path::Path>,
) -> Result<MergedReport, FederationRunError> {
    let slot_results = fan_out(nodes, assignments, flows, passthrough, RemoteFormat::Json)?;
    let results = fold_slot_results(nodes, &slot_results)?;
    pull_artifacts(nodes, pull_to)?;
    Ok(merge_reports(&results))
}

/// Every node passes its readiness check, then each slot's flows run on
/// its node over ssh, all at once: what each slot exited with and printed.
pub(super) fn fan_out(
    nodes: &[NodeSpec],
    assignments: &[SlotAssignment],
    flows: &[String],
    (passthrough, sent): (&[String], &crate::values_ahead::Sent),
    format: RemoteFormat,
) -> Result<Vec<SlotResult>, FederationRunError> {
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
        let argv = remote_argv_as(
            node,
            &slot_flows,
            &assignment.device,
            (&slot_passthrough(node, passthrough), sent),
            format,
        );
        // the slots run at once and none reads the caller's input: each
        // gets the values and then the end of its input
        let mut child = std::process::Command::new("ssh")
            .args(&argv)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| FederationRunError::Spawn {
                node: node.name.clone(),
                source: e,
            })?;
        if let Some(mut to) = child.stdin.take() {
            let ahead = sent.bytes();
            // a node that ends before reading them has said why on its own
            std::thread::spawn(move || {
                use std::io::Write;
                let _ = to.write_all(&ahead);
            });
        }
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

    Ok(slot_results)
}

/// Copy each node's `--debug-output` files under `pull_to`, when one was
/// asked for: a copy that fails fails the run.
pub(super) fn pull_artifacts(
    nodes: &[NodeSpec],
    pull_to: Option<&std::path::Path>,
) -> Result<(), FederationRunError> {
    let Some(local_dir) = pull_to else {
        return Ok(());
    };
    let local = local_dir.display().to_string();
    for node in nodes {
        let pull = run_rsync(&artifact_pull_argv(node, FED_ARTIFACT_DIR, &local)).map_err(|e| {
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
    Ok(())
}
