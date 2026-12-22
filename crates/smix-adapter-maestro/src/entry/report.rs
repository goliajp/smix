use super::*;

mod exit_code;
mod stopped;
pub use exit_code::parse_error_exit;
pub(super) use exit_code::{exit_with_no_session, run_error_to_exit, step_exit};
pub(super) use stopped::{Stopped, stopped_before_a_step};
pub use stopped::{StoppedAt, unstarted_report};

/// The run's time on one stderr line, before the summary line.
pub(super) fn print_time(t: &crate::RunTiming) {
    let steps: u64 = t.steps.iter().map(|s| s.wall_ms).sum();
    eprintln!(
        "time: {} ms — setup {} ms, steps {steps} ms, teardown {} ms",
        t.total_ms, t.setup_ms, t.teardown_ms
    );
}

// `run-summary.json`, beside the per-step files the adapter writes as
// each step ends.
pub(super) fn write_debug_output(
    dir: &Path,
    flow: &Path,
    result: &Result<crate::RunReport, crate::RunError>,
    recorded: &Recorded,
    timing: &crate::RunTiming,
) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut summary = build_summary_json(flow, result.as_ref(), recorded);
    summary["timing"] = timing.to_json();
    let path = dir.join("run-summary.json");
    std::fs::write(
        path,
        serde_json::to_vec_pretty(&summary).unwrap_or_default(),
    )?;
    Ok(())
}

fn build_summary_json(
    flow: &Path,
    result: Result<&crate::RunReport, &crate::RunError>,
    recorded: &Recorded,
) -> serde_json::Value {
    use serde_json::json;
    match result {
        Ok(report) => with_chains(
            json!({
                "flow": flow.display().to_string(),
                "runOutcome": "success",
                "warnings": report.warnings,
                // Per-step trace for post-mortem. Empty
                // unless --debug-output was set.
                "steps": recorded.steps,
            }),
            smix_driver::chain::listed(&recorded.chains),
        ),
        Err(e) => with_chains(
            json!({
                "flow": flow.display().to_string(),
                "runOutcome": "failure",
                "warnings": recorded.warnings,
                "error": e.to_string(),
                // Partial trace up to the failing step.
                "steps": recorded.steps,
            }),
            smix_driver::chain::listed(&recorded.chains),
        ),
    }
}

/// What a run's steps left for its json: the per-step records, how each
/// chain ended, and the warnings, which a failed run has no report for.
#[derive(Default)]
pub(crate) struct Recorded {
    pub steps: Vec<crate::StepDebugRecord>,
    pub chains: Vec<(usize, smix_driver::chain::Ended)>,
    pub warnings: Vec<String>,
}

/// `payload` with the run's chains beside its other keys.
fn with_chains(
    mut payload: serde_json::Value,
    chains: serde_json::Map<String, serde_json::Value>,
) -> serde_json::Value {
    if let serde_json::Value::Object(o) = &mut payload {
        o.extend(chains);
    }
    payload
}

pub(super) fn emit_json_success(
    flow: &Path,
    report: &crate::RunReport,
    recorded: &Recorded,
    timing: &crate::RunTiming,
) {
    println!(
        "{}",
        serde_json::to_string(&json_success_payload(flow, report, recorded, timing))
            .unwrap_or_default()
    );
}

pub(super) fn json_success_payload(
    flow: &Path,
    report: &crate::RunReport,
    recorded: &Recorded,
    timing: &crate::RunTiming,
) -> serde_json::Value {
    let mut payload = build_summary_json(flow, Ok(report), recorded);
    let (mut total, mut skipped, mut expanded) = (0, 0, 0);
    aggregate(report, &mut total, &mut skipped, &mut expanded);
    payload["ok"] = true.into();
    payload["skipped"] = skipped.into();
    payload["expandedSubflows"] = expanded.into();
    payload["timing"] = timing.to_json();
    payload
}

pub(super) fn emit_json_failure(
    flow: &Path,
    err: &crate::RunError,
    failed_step: Option<usize>,
    recorded: &Recorded,
    timing: &crate::RunTiming,
) {
    let payload = json_failure_line(flow, err, failed_step, recorded, timing);
    println!("{}", serde_json::to_string(&payload).unwrap_or_default());
}

/// The line a run that failed prints: what failed, and beside `ok` whose
/// failure it is.
pub(super) fn json_failure_line(
    flow: &Path,
    err: &crate::RunError,
    failed_step: Option<usize>,
    recorded: &Recorded,
    timing: &crate::RunTiming,
) -> serde_json::Value {
    let mut payload = json_failure_payload(flow, err, failed_step, recorded);
    if let (crate::RunError::Sdk(f), Some(read)) = (err, failed_read(timing)) {
        let failure = &mut payload["failure"];
        failure["code"] = serde_json::json!(f.code.as_str());
        read.write_into(failure);
    }
    payload["ok"] = false.into();
    payload["cause"] = cause_of(err).as_str().into();
    payload["timing"] = timing.to_json();
    payload
}

/// What a read-back read in the step the run stopped in, when one failed it.
fn failed_read(timing: &crate::RunTiming) -> Option<crate::timing::ReadFailed> {
    timing.steps.last().and_then(crate::StepTiming::read_failed)
}

/// Whose failure a run that stopped in a step is: the step's own failure
/// says; a flow written wrong is the flow's, a file that could not be
/// read the machine's.
pub(super) fn cause_of(err: &crate::RunError) -> Cause {
    match err {
        crate::RunError::Sdk(f) => f.cause,
        crate::RunError::Parse(e) if e.flow_is_invalid() => Cause::Flow,
        crate::RunError::Parse(_) | crate::RunError::Io(_) => Cause::Host,
        crate::RunError::UnknownDirection(_) | crate::RunError::RunFlowCycle(_) => Cause::Flow,
    }
}

/// `failed_step` is the step the run stopped in, counted as the `STEP n`
/// lines count; `None` when it stopped before the first.
pub(super) fn json_failure_payload(
    flow: &Path,
    err: &crate::RunError,
    failed_step: Option<usize>,
    recorded: &Recorded,
) -> serde_json::Value {
    use serde_json::json;
    // For SDK failures, surface the ExpectationFailure's own
    // structured form when we can. For parse/io/unknown, plain string.
    if let crate::RunError::Sdk(f) = err {
        let mut payload = json!({
            "flow": flow.display().to_string(),
            "runOutcome": "failure",
            "warnings": recorded.warnings,
            "failure": {
                "code": format!("{:?}", f.code),
                "cause": f.cause.as_str(),
                "judgesTheScreen": f.judges_the_screen(),
                "message": f.message,
                "stepIndex": failed_step,
                "selector": f.selector.as_ref().map(|s| format!("{s:?}")),
                "suggestions": f.suggestions,
                "visibleCount": f.visible_elements.len(),
            }
        });
        if let Some(read) = &f.typed {
            let failure = &mut payload["failure"];
            failure["code"] = json!(f.code.as_str());
            crate::timing::write_typing_read(&mut failure["typed"], read, true);
        }
        with_chains(payload, smix_driver::chain::listed(&recorded.chains))
    } else {
        build_summary_json(flow, Err(err), recorded)
    }
}

pub(super) fn aggregate(
    report: &RunReport,
    total: &mut usize,
    skipped: &mut usize,
    expanded: &mut usize,
) {
    *total += report.steps.len();
    for step in &report.steps {
        if matches!(step, RunStepReport::Skipped { .. }) {
            *skipped += 1;
        }
        if let RunStepReport::ExpandedSubflow { inner: sub, .. } = step {
            *expanded += 1;
            aggregate(sub, total, skipped, expanded);
        }
    }
}

pub(super) fn print_summary(report: &RunReport) {
    let mut total = 0;
    let mut skipped = 0;
    let mut expanded = 0;
    aggregate(report, &mut total, &mut skipped, &mut expanded);
    let warnings = report.warnings.len();
    let payload = serde_json::json!({
        "ok": true,
        "steps": total,
        "warnings": warnings,
        "skipped": skipped,
        "expandedSubflows": expanded,
    });
    println!("{payload}");
    eprintln!(
        "summary: {total} steps, {warnings} warnings, {skipped} skipped, {expanded} expanded subflows"
    );
}
