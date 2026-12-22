//! Running a flow: the step loop, its debug records, and the popups it clears.

use super::*;

/// What a run comes to once its settings were put back (`unrestored`
/// lists the ones that could not be), and whether it failed after its
/// steps had all passed: that failure belongs to no step, and its cause
/// is the first unrestored setting's.
fn ended(
    unrestored: &[environment::Refusal],
    ran: Result<RunReport, RunError>,
) -> (Result<RunReport, RunError>, bool) {
    let said = || {
        let lines: Vec<&str> = unrestored.iter().map(|(_, l)| l.as_str()).collect();
        lines.join("; ")
    };
    match (unrestored, ran) {
        ([], ran) => (ran, false),
        ([(cause, _), ..], Ok(_)) => (Err(refused::refused(*cause, said()).into()), true),
        ([_, ..], Err(e)) => {
            eprintln!("warning: {}", said());
            (Err(e), false)
        }
    }
}

#[cfg(test)]
#[path = "run_loop_tests.rs"]
mod ended_tests;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// Walk the flow and dispatch each step. Returns the aggregate
    /// report. Per-variant graceful behaviors are documented at the
    /// module level.
    pub async fn run(&mut self, flow: &Flow) -> Result<RunReport, RunError> {
        self.said_once.clear();
        self.said_never_set.clear();
        self.warned.clear();
        // Seed last_bundle so a bare `stopApp` at the top of a flow can
        // target the declared appId. Subsequent launchApp overrides it.
        if self.last_bundle.is_none() && !flow.app_id.is_empty() {
            self.last_bundle = Some(flow.app_id.clone());
        }
        if self.launch_activity.is_none() {
            self.launch_activity = flow.launch_activity.clone();
        }
        // here and not in `run_steps`, which every subflow runs through
        let notice =
            crate::retired::notice(std::env::var_os(crate::retired::TAP_OCR_POLL_MS).as_deref());
        if let Some(n) = &notice {
            // a retry and a second flow file are runs of their own
            crate::retired::SAID.call_once(|| (self.warn)(n));
            self.warned.push(n.clone());
        }
        let mut ran = self.run_steps(&flow.steps).await;
        // again and not only as each was printed: a later step can type the
        // secret an earlier warning quoted
        let warned: Vec<String> = self.warned.iter().map(|w| self.unsaid(w)).collect();
        self.warned = warned;
        if let Ok(report) = &mut ran {
            report.warnings.clone_from(&self.warned);
        }
        // put back what `setEnvironment` changed, however the run ended
        let (ended, after_the_steps) = ended(&self.restore_environment().await, ran);
        self.failed_after_the_steps = after_the_steps;
        // the last mask: a step's own record is masked again after its copy is
        // made, and a subflow does not come through here
        ended.map_err(|e| match e {
            RunError::Sdk(e) => RunError::Sdk(e.without_what_is_left(&self.secrets)),
            other => other,
        })
    }

    pub(crate) async fn run_steps(&mut self, steps: &[Step]) -> Result<RunReport, RunError> {
        let mut report = RunReport::default();
        for (at, step) in steps.iter().enumerate() {
            self.step_index += 1;
            let idx = self.step_index;
            let step_summary = summarize_step_verb(step);
            // Before it runs, not after and not all of them up front:
            // the last line in the log is then the step that was in
            // flight when the run stopped.
            eprintln!("STEP {idx}: {}", crate::entry::summarize_step(step));
            let warned = report.warnings.len();
            let enclosing = (self.running_step, self.running_at);
            (self.running_step, self.running_at) = (idx, at);
            let (outcome_result, wall_ms) =
                Box::pin(self.timed_step(Some(idx), step, &mut report.warnings)).await;
            (self.running_step, self.running_at) = enclosing;
            // said as the step ends, not with the run: a warning about an
            // earlier step is most needed when a later one fails, and that
            // run never reaches the end; and a subflow's warnings live in
            // its own report, which the end of the run does not read
            for w in &report.warnings[warned..] {
                let said = self.unsaid(w);
                (self.warn)(&said);
                self.warned.push(said);
            }
            let debug_record = match &outcome_result {
                Ok(outcome) => {
                    self.write_step_debug(idx, &step_summary, StepOutcome::Ok(outcome), wall_ms)
                        .await
                }
                Err(e) => {
                    let read = self.timing.last().and_then(|steps| steps.last());
                    let failed =
                        StepOutcome::Failed(e, read.and_then(crate::StepTiming::read_failed));
                    self.write_step_debug(idx, &step_summary, failed, wall_ms)
                        .await
                }
            };
            if let Some(rec) = debug_record {
                self.debug_records.push(rec);
            }
            let outcome = match outcome_result {
                Ok(outcome) => outcome,
                Err(e) => {
                    // Symmetric with the SKIPPED line below, and for
                    // the variants whose text this cannot reach: an
                    // authoring error names its own cause but not the
                    // step it happened at.
                    eprintln!("STEP {idx}: {step_summary} → FAILED ({wall_ms} ms)");
                    return Err(attribute_to_step(e, idx, step, &step_summary));
                }
            };
            // Surface a Skipped `reason` on stderr as each step
            // completes. The reason otherwise only lands in
            // `--debug-output/step-N.json`, so consumers running under
            // `stdio: inherit` (or without `--debug-output`) never see
            // WHY a conditional runFlow or optional tapOn was skipped.
            // One stderr line keeps it greppable. Non-Skipped outcomes
            // stay quiet.
            let said = outcome.said();
            eprintln!("STEP {idx}: {step_summary} → {said} ({wall_ms} ms)");
            report.steps.push(outcome);
        }
        Ok(report)
    }

    /// Write `<debug_output>/step-<N>-<verb>.json` with the step
    /// outcome. On failure additionally emits `step-<N>-fail.png` via
    /// `App::screenshot` AND `step-<N>-fail.tree.json` via `App::tree`
    /// Best-effort: any I/O, screenshot, or tree error
    /// is logged to stderr but does not affect the run result.
    ///
    /// Returns a [`StepDebugRecord`] with the paths + timing +
    /// verdict for aggregation into `run-summary.json`. Returns `None`
    /// when `--debug-output` is not set.
    pub(crate) async fn write_step_debug(
        &self,
        idx: usize,
        step_summary: &str,
        outcome: StepOutcome<'_>,
        wall_ms: u64,
    ) -> Option<StepDebugRecord> {
        let dir = self.debug_output.as_ref()?;
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("WARN: debug-output mkdir {dir:?} failed: {e}");
            return None;
        }
        // Verb slug from "tapOn (optional)" → "tapon", or empty → "step".
        let verb_slug: String = step_summary
            .split_whitespace()
            .next()
            .unwrap_or("step")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let base = dir.join(format!("step-{idx}-{verb_slug}"));
        let mut record = serde_json::json!({
            "index": idx,
            "summary": step_summary,
            "wallMs": wall_ms,
        });
        let mut png_path_rec: Option<PathBuf> = None;
        let mut tree_path_rec: Option<PathBuf> = None;
        let mut failure_kind_rec: Option<String> = None;
        let mut failure_message_rec: Option<String> = None;
        let verdict = match &outcome {
            StepOutcome::Ok(rep) => {
                rep.write_into(&mut record);
                rep.verdict().to_string()
            }
            StepOutcome::Failed(err, read) => {
                let kind = failure_kind(err);
                let message = err.to_string();
                failure_kind_rec = Some(kind.clone());
                failure_message_rec = Some(message.clone());
                let mut fail = serde_json::json!({
                    "kind": kind,
                    "message": message,
                });
                if let RunError::Sdk(f) = err
                    && let Some(read) = &f.typed
                {
                    crate::timing::write_typing_read(&mut fail["typed"], read, true);
                }
                if let (RunError::Sdk(f), Some(read)) = (err, read) {
                    fail["code"] = serde_json::json!(f.code.as_str());
                    fail["cause"] = serde_json::json!(f.cause.as_str());
                    read.write_into(&mut fail);
                }
                let png_path = base.with_extension("fail.png");
                match self.app.screenshot().await {
                    Ok(mut bytes) => {
                        // Auto-annotate the fail screenshot with a
                        // corner banner + a red circle approximately
                        // centered (viewport 50%, 50%). The circle is
                        // placed blind rather than on the failing
                        // element because selector→pixel resolution is
                        // not available here. `--no-fail-annotate`
                        // disables. Best-effort: on annotation failure
                        // ship the raw bytes.
                        if !self.no_fail_annotate {
                            let annotations = vec![
                                crate::AnnotationSpec::Circle {
                                    at: crate::AnnotationPos::Normalized { nx: 0.5, ny: 0.5 },
                                    color: "red".into(),
                                    radius: 60,
                                    stroke: 6,
                                },
                                crate::AnnotationSpec::Text {
                                    at: crate::AnnotationPos::Pixel { x: 20, y: 40 },
                                    content: format!("step {}: FAIL", idx),
                                    color: "red".into(),
                                    size: 28.0,
                                },
                                crate::AnnotationSpec::Text {
                                    at: crate::AnnotationPos::Pixel { x: 20, y: 76 },
                                    content: step_summary.to_string(),
                                    color: "yellow".into(),
                                    size: 18.0,
                                },
                            ];
                            match crate::annotate_bridge::render_yaml_annotations(
                                &bytes,
                                &annotations,
                            ) {
                                Ok((annotated, _warns)) => {
                                    bytes = annotated;
                                    fail["annotated"] = serde_json::json!(true);
                                }
                                Err(e) => {
                                    fail["annotateError"] = serde_json::json!(e.to_string());
                                }
                            }
                        }
                        let mut warns: Vec<String> = Vec::new();
                        match crate::output::write_yaml_output_lenient(
                            &png_path, &bytes, &mut warns,
                        ) {
                            Some(written) => {
                                fail["screenshotPath"] =
                                    serde_json::json!(written.display().to_string());
                                png_path_rec = Some(written);
                            }
                            None => {
                                for w in warns {
                                    eprintln!("WARN: {w}");
                                }
                            }
                        }
                    }
                    Err(e) => {
                        fail["screenshotError"] = serde_json::json!(e.to_string());
                    }
                }
                // Snapshot the a11y tree alongside the fail PNG so
                // post-mortem analysis can see what the runner
                // saw, not just what the sim rendered. Best-effort;
                // any tree() error is recorded but does not affect
                // the run result.
                let tree_path = base.with_extension("fail.tree.json");
                match self.app.tree().await {
                    Ok(tree) => {
                        let tree_bytes = self
                            .scrubbed_json(&smix_sdk::masked(&tree))
                            .unwrap_or_default()
                            .into_bytes();
                        let mut warns: Vec<String> = Vec::new();
                        match crate::output::write_yaml_output_lenient(
                            &tree_path,
                            &tree_bytes,
                            &mut warns,
                        ) {
                            Some(written) => {
                                fail["treePath"] = serde_json::json!(written.display().to_string());
                                tree_path_rec = Some(written);
                            }
                            None => {
                                for w in warns {
                                    eprintln!("WARN: {w}");
                                }
                            }
                        }
                    }
                    Err(e) => {
                        fail["treeError"] = serde_json::json!(e.to_string());
                    }
                }
                record["outcome"] = serde_json::json!({ "failed": fail });
                "failed".to_string()
            }
        };
        // the chain's end as the run's list holds it, not written a second time
        let chain_hit = self
            .chains_walked
            .iter()
            .rev()
            .find(|(s, _)| *s == idx)
            .map(|(_, e)| e.fields());
        if let (Some(fields), serde_json::Value::Object(rec)) = (&chain_hit, &mut record) {
            rec.extend(fields.clone());
        }
        let json_path = base.with_extension("json");
        let mut warns: Vec<String> = Vec::new();
        let json_written = crate::output::write_yaml_output_lenient(
            &json_path,
            self.scrubbed_json(&record).unwrap_or_default().as_bytes(),
            &mut warns,
        );
        if json_written.is_none() {
            for w in warns {
                eprintln!("WARN: {w}");
            }
        }
        let final_json_path = json_written.unwrap_or(json_path);
        Some(StepDebugRecord {
            n: idx,
            verb: verb_slug,
            summary: step_summary.to_string(),
            verdict,
            wall_ms,
            json_path: final_json_path,
            png_path: png_path_rec,
            tree_path: tree_path_rec,
            failure_kind: failure_kind_rec,
            failure_message: failure_message_rec,
            chain_hit,
        })
    }

    /// Poll the smix runner for any SpringBoard / share-sheet
    /// alert currently on screen and tap the first non-cancel button. iOS
    /// 17+ raises an "Open in <App>?" alert after `simctl openurl` against
    /// a registered custom scheme; without dismissing it every subsequent
    /// step races a popup overlay the host-resolver does not see. Best-
    /// effort: silently no-ops when no popup surfaces inside the 3s budget.
    pub(crate) async fn dismiss_open_link_popup(&mut self) -> Result<(), ExpectationFailure> {
        for _ in 0..6 {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let popups = self.app.system_popups().await?;
            let Some(popup) = popups.into_iter().next() else {
                continue;
            };
            let Some(button) = popup
                .buttons
                .iter()
                .find(|b| b.role != "cancel" && !b.dangerous)
                .or_else(|| popup.buttons.first())
            else {
                return Ok(());
            };
            let _ = self.app.system_popup_action(&popup.id, &button.id).await?;
            return Ok(());
        }
        Ok(())
    }

    /// Recursive body runner for `repeat` / `retry`. Re-uses
    /// the caller's `warnings` collector + does not push outer-level
    /// `RunStepReport`. Box-pinned at call sites (async-trait Send
    /// recursion bound).
    pub(crate) async fn run_steps_inner(
        &mut self,
        steps: &[Step],
        warnings: &mut Vec<String>,
    ) -> Result<(), RunError> {
        for step in steps {
            let (result, _) = Box::pin(self.timed_step(None, step, warnings)).await;
            // a block reports one result; a skip inside it would leave no trace
            if let RunStepReport::Skipped { reason, .. } = result? {
                warnings.push(format!("inside a block: {reason}"));
            }
        }
        Ok(())
    }
}
