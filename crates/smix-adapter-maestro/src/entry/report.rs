use super::*;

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
                "error": e.to_string(),
                // Partial trace up to the failing step.
                "steps": recorded.steps,
            }),
            smix_driver::chain::listed(&recorded.chains),
        ),
    }
}

/// What a run's steps left for its json: the per-step records and how each
/// chain ended.
#[derive(Default)]
pub(crate) struct Recorded {
    pub steps: Vec<crate::StepDebugRecord>,
    pub chains: Vec<(usize, smix_driver::chain::Ended)>,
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
    payload["ok"] = false.into();
    payload["cause"] = cause_of(err).as_str().into();
    payload["timing"] = timing.to_json();
    payload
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
        let payload = json!({
            "flow": flow.display().to_string(),
            "runOutcome": "failure",
            "failure": {
                "code": format!("{:?}", f.code),
                "cause": f.cause.as_str(),
                "judgesTheScreen": f.code.judges_the_screen(),
                "message": f.message,
                "stepIndex": failed_step,
                "selector": f.selector.as_ref().map(|s| format!("{s:?}")),
                "suggestions": f.suggestions,
                "visibleCount": f.visible_elements.len(),
            }
        });
        with_chains(payload, smix_driver::chain::listed(&recorded.chains))
    } else {
        build_summary_json(flow, Err(err), recorded)
    }
}

/// A run that stopped before its first step: the exit code, and the
/// sentence for stderr.
pub(super) struct Stopped {
    pub(super) code: u8,
    pub(super) said: String,
    /// Whose failure it is.
    pub(super) cause: Cause,
}

impl Stopped {
    pub(super) fn new(cause: Cause, code: u8, said: String) -> Self {
        Self { code, said, cause }
    }

    /// A flow that did not parse: the flow's when it is written wrong, the
    /// machine's when it, or a file it names, could not be read.
    pub(super) fn parse(e: &crate::ParseError, said: String) -> Self {
        let cause = if e.flow_is_invalid() {
            Cause::Flow
        } else {
            Cause::Host
        };
        Self::new(cause, parse_error_exit(e), said)
    }
}

/// What a run that reached no step prints with the JSON format: the flow
/// it was, and why it did not start, under the names a run that failed in
/// a step uses, and whose failure it is. A batch then answers once for
/// every flow it was given.
pub fn unstarted_report(
    flow: &Path,
    said: &str,
    cause: Cause,
) -> serde_json::Map<String, serde_json::Value> {
    let said = said.strip_prefix("error: ").unwrap_or(said);
    [
        ("ok", false.into()),
        ("flow", flow.display().to_string().into()),
        ("runOutcome", "failure".into()),
        ("cause", cause.as_str().into()),
        ("error", said.into()),
    ]
    .into_iter()
    .map(|(name, value): (&str, serde_json::Value)| (name.to_string(), value))
    .chain(smix_driver::chain::listed(&[]))
    .collect()
}

/// What a run was doing when it stopped before its first step. One exit
/// code is given at more than one of them, so a record of the run that
/// names why it stopped reads this beside the code.
///
/// The enum is exhaustive on purpose: a reader matches every variant with
/// no catch-all arm, so a variant added here is a breaking change and
/// comes with a major version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoppedAt {
    /// Reading the flow file, the files it names and the apps config.
    ReadingTheFlow,
    /// Reaching the runner on the port and seeing whose device it drives.
    ReachingTheRunner,
    /// Opening the runner session the steps go through.
    OpeningTheSession,
    /// Quietening animations and bringing the app to the foreground.
    PreparingTheDevice,
}

/// Say why the run stopped, and return its exit code.
pub(super) fn stopped_before_a_step(
    args: &FlowArgs,
    s: &Stopped,
    at: StoppedAt,
    outcome: &mut FlowOutcome,
) -> u8 {
    eprintln!("{}", s.said);
    if args.format == OutputFormat::Json {
        let report = serde_json::Value::Object(unstarted_report(&args.flow, &s.said, s.cause));
        println!("{report}");
        outcome.reported_json = true;
    }
    outcome.stopped = Some(at);
    s.code
}

/// What `smix run` exits with for a flow file that is wrong, in any way.
const FLOW_INVALID: u8 = 4;

/// The exit code for a flow that did not parse: the file is wrong, or it
/// (or a file it names) could not be read.
pub fn parse_error_exit(e: &crate::ParseError) -> u8 {
    if e.flow_is_invalid() { FLOW_INVALID } else { 1 }
}

pub(super) fn run_error_to_exit(e: &RunError) -> u8 {
    match e {
        RunError::Parse(e) => parse_error_exit(e),
        // a runner that hung up on a step stopped mid-request: the code of a
        // runner that is not there, read from the failure's mark
        RunError::Sdk(f) if f.runner_hung_up => 6,
        RunError::Sdk(_) => 3,
        RunError::UnknownDirection(_) | RunError::RunFlowCycle(_) => FLOW_INVALID,
        RunError::Io(_) => 1,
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

#[cfg(test)]
mod tests {
    use super::*;
    use smix_sdk::{ExpectationFailure, FailureInit};

    /// The exit code is how a script tells a flow file that is wrong from a
    /// step that failed on the device: 4 is the file, whichever way it is
    /// wrong, 3 the step, 1 a file that could not be read.
    #[test]
    fn a_run_error_exits_by_what_went_wrong() {
        let sdk = ExpectationFailure::new(FailureInit {
            message: "m".to_string(),
            ..FailureInit::caused_by(smix_sdk::FailureCode::DriverError.usual_cause())
        });
        let cases = [
            (
                RunError::Parse(crate::ParseError::MissingField("appId".into())),
                4,
            ),
            (RunError::Parse(crate::ParseError::Io("gone".into())), 1),
            (RunError::Sdk(sdk.clone()), 3),
            (
                RunError::Sdk(ExpectationFailure::new(FailureInit {
                    runner_hung_up: true,
                    ..FailureInit::caused_by(smix_sdk::Cause::Unknown)
                })),
                6,
            ),
            (RunError::UnknownDirection("sideways".into()), 4),
            (RunError::RunFlowCycle("a.yaml".into()), 4),
            (RunError::Io("gone".into()), 1),
        ];
        for (e, code) in &cases {
            assert_eq!(run_error_to_exit(e), *code, "{e}");
        }
    }
}
