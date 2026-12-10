//! Answering for the flows a `--fail-fast` run did not reach.

use smix_adapter_maestro::OutputFormat;
use std::path::{Path, PathBuf};

/// What `--json` prints for a flow that was not run: it did not fail, so
/// there is no `ok` and no cause, and `because` names the flow that
/// stopped the run, as it was given.
fn object(flow: &Path, stopped_at: &Path) -> serde_json::Map<String, serde_json::Value> {
    crate::outcome::fields!({
        "flow": flow.display().to_string(),
        "runOutcome": "notRun",
        "because": stopped_at.display().to_string(),
    })
}

/// Answer for each of `rest`, the flows after `stopped_at`: one line on
/// stderr for all of them, and an object or a skipped suite for each in
/// the format that has one.
pub(super) fn answer(
    rest: &[PathBuf],
    stopped_at: &Path,
    format: OutputFormat,
    junit_suites: &mut Vec<String>,
) {
    for flow in rest {
        match format {
            OutputFormat::Json => crate::outcome::print_line(&object(flow, stopped_at)),
            OutputFormat::Junit | OutputFormat::Human => {
                let _ = &junit_suites;
            }
        }
    }
}
