//! Answering for the flows a run did not reach: `--fail-fast` stopped it, or
//! its device may not be reached any more.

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

/// What stopped the run before the rest of its flows.
#[derive(Clone, Copy)]
pub(super) enum Because {
    FailFast,
    /// The device may not be reached any more, as the flow before says.
    TheDevice,
}

/// Answer for each of `rest`, the flows after `stopped_at`: one line on
/// stderr for all of them, and an object or a skipped suite for each in
/// the format that has one.
pub(super) fn answer(
    rest: &[PathBuf],
    stopped_at: &Path,
    because: Because,
    format: OutputFormat,
    junit_suites: &mut Vec<String>,
) {
    if rest.is_empty() {
        return;
    }
    eprintln!(
        "smix run: {} flow{} not run, skipped and not failed: {} stopped the run at {}",
        rest.len(),
        if rest.len() == 1 { "" } else { "s" },
        match because {
            Because::FailFast => "--fail-fast",
            Because::TheDevice => "a device that may not be reached any more",
        },
        stopped_at.display()
    );
    for flow in rest {
        match format {
            OutputFormat::Json => crate::outcome::print_line(&object(flow, stopped_at)),
            OutputFormat::Junit => {
                junit_suites.push(smix_adapter_maestro::junit_not_run(flow, stopped_at))
            }
            OutputFormat::Human => {}
        }
    }
}
