use super::*;

/// What a node that failed and answered for no flow says beside its
/// cause, under the names a single flow that reached no step uses.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct NoFlowReachedAStep {
    #[serde(rename = "runOutcome")]
    pub run_outcome: String,
    pub error: String,
}

impl NoFlowReachedAStep {
    /// `None` for a node that exited 0 or answered for a flow.
    #[must_use]
    pub fn of(result: &NodeResult) -> Option<Self> {
        if result.exit == 0 || !result.reports.is_empty() {
            return None;
        }
        let (name, exit) = (&result.name, result.exit);
        let why = if is_transport_failure(exit) {
            format!("ssh did not reach node '{name}' (exit {exit})")
        } else {
            format!("node '{name}' exited {exit} and answered for no flow")
        };
        // the names and the outcome word are the flow's own report's
        let flow = smix_adapter_maestro::unstarted_report(
            std::path::Path::new(""),
            &format!("{why}: none of its flows reached a step"),
            super::merge::failed_node_cause(result),
        );
        let said = |name: &str| match &flow[name] {
            serde_json::Value::String(said) => said.clone(),
            other => unreachable!("a flow that reached no step says `{name}` in words: {other}"),
        };
        Some(Self {
            run_outcome: said("runOutcome"),
            error: said("error"),
        })
    }
}
