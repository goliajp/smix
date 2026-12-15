//! What a run reports: per step, per flow, and the errors, with the step they came from.

use super::*;

/// Outcome of a single [`Step`] dispatch.
#[derive(Debug)]
pub enum RunStepReport {
    /// Step executed normally.
    Ok,
    /// Step set settings; each says whether it read back as asked.
    Set(Vec<crate::SettingReadBack>),
    /// Step typed into a field and carries the runner's reading.
    Typed(smix_sdk::TypedRead),
    /// Step was deliberately skipped (graceful warn path).
    Skipped {
        /// Human-readable explanation surfaced to logs / warnings.
        reason: String,
        /// The reading that caused an optional block to skip.
        typed: Option<smix_sdk::TypedRead>,
    },
    /// Step was a `runFlow` / `runFlowConditional` whose inner flow was
    /// expanded and run. The nested report holds the inner step outcomes.
    ExpandedSubflow {
        /// Absolute path of the subflow that was expanded.
        path: PathBuf,
        /// Inner report (boxed to keep enum variant size bounded).
        inner: Box<RunReport>,
    },
}

impl RunStepReport {
    pub(super) fn skipped(reason: String) -> Self {
        Self::Skipped {
            reason,
            typed: None,
        }
    }

    pub(crate) fn typed(&self) -> Option<&smix_sdk::TypedRead> {
        match self {
            Self::Typed(read) => Some(read),
            Self::Skipped { typed, .. } => typed.as_ref(),
            Self::Ok | Self::Set(_) | Self::ExpandedSubflow { .. } => None,
        }
    }

    /// The verdict word of a step that did not fail.
    pub(crate) fn verdict(&self) -> &'static str {
        match self {
            Self::Ok | Self::Set(_) | Self::Typed(_) => "ok",
            Self::Skipped { .. } => "skipped",
            Self::ExpandedSubflow { .. } => "expanded-subflow",
        }
    }

    /// What the `STEP n:` line says once the step has ended.
    pub(crate) fn said(&self) -> String {
        match self {
            Self::Ok | Self::Set(_) | Self::Typed(_) | Self::ExpandedSubflow { .. } => "ok".into(),
            Self::Skipped { reason, .. } => format!("SKIPPED: {reason}"),
        }
    }

    /// What the step set and whether each read back; empty for a step
    /// that set nothing.
    pub(crate) fn read_back(&self) -> &[crate::SettingReadBack] {
        match self {
            Self::Set(read) => read,
            Self::Ok | Self::Typed(_) | Self::Skipped { .. } | Self::ExpandedSubflow { .. } => &[],
        }
    }

    /// Write this result into a step's debug record.
    pub(crate) fn write_into(&self, record: &mut serde_json::Value) {
        use serde_json::json;
        record["outcome"] = match self {
            Self::Ok | Self::Set(_) | Self::Typed(_) => json!("ok"),
            Self::Skipped { reason, .. } => json!({ "skipped": reason }),
            Self::ExpandedSubflow { path, .. } => {
                json!({ "expandedSubflow": path.display().to_string() })
            }
        };
        if let Self::Set(read) = self {
            record["readBack"] = crate::timing::read_back_json(read);
        }
        if let Some(read) = self.typed() {
            crate::timing::write_typing_read(record, read, matches!(self, Self::Skipped { .. }));
        }
    }
}

/// Per-step trace record populated when `--debug-output` is
/// set. Feeds an enriched `run-summary.json` and separately-written
/// `step-<N>-<verb>.tree.json` on failure.
#[derive(Debug, Clone, serde::Serialize)]
#[non_exhaustive]
pub struct StepDebugRecord {
    /// 1-based step index inside the flow.
    pub n: usize,
    /// Verb slug (e.g. `"tapon"`, `"assertvisible"`).
    pub verb: String,
    /// Human-readable summary of the step (e.g. `"tapOn Sign In"`).
    pub summary: String,
    /// Terminal verdict — `"ok"` | `"skipped"` | `"expanded-subflow"` | `"failed"`.
    pub verdict: String,
    /// Wall-clock milliseconds the step took (dispatch + I/O + wait).
    pub wall_ms: u64,
    /// Relative path (under the debug-output dir) of the per-step
    /// outcome JSON. Always present.
    pub json_path: PathBuf,
    /// Relative path of the fail-annotated PNG. Present on failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub png_path: Option<PathBuf>,
    /// Relative path of the a11y tree JSON snapshot. Present on
    /// failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_path: Option<PathBuf>,
    /// On failure: kind slug from `failure_kind(err)`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_kind: Option<String>,
    /// On failure: `err.to_string()` for grep-friendly display.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_message: Option<String>,
    /// How the step's `fallback:` chain ended, under its one name; absent
    /// for a step that walked no chain.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub chain_hit: Option<serde_json::Map<String, serde_json::Value>>,
}

/// Aggregate report for one [`Adapter::run`] invocation.
#[derive(Debug, Default)]
pub struct RunReport {
    /// Per-step outcome in execution order.
    pub steps: Vec<RunStepReport>,
    /// Free-form warning messages (graceful skips, G10 clear_state warns,
    /// unsupported inner-subflow command warns).
    pub warnings: Vec<String>,
}

/// Runtime dispatch errors.
// ExpectationFailure is a deliberately rich AI-readable error (≈280 B
// for visibleElements + suggestions + deviceLog). Boxing the Sdk variant
// would buy lint compliance at the cost of an extra allocation per
// graceful path; matches the workspace-level rationale for
// `result_large_err = "allow"` in `Cargo.toml`.
#[allow(
    clippy::large_enum_variant,
    reason = "The SDK variant preserves the structured expectation failure and its screen evidence"
)]
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// An underlying smix-sdk call failed (and was not graceful-swallowed).
    #[error("sdk: {0}")]
    Sdk(#[from] ExpectationFailure),
    /// A subflow yaml failed to parse (non-graceful variants).
    #[error("parse: {0}")]
    Parse(#[from] ParseError),
    /// `scrollUntilVisible` got an unknown direction.
    #[error("unknown direction: {0}")]
    UnknownDirection(String),
    /// `runFlow` recursion re-entered an in-progress file.
    #[error("runFlow cycle at {0}")]
    RunFlowCycle(PathBuf),
    /// I/O failure resolving a subflow path.
    #[error("io: {0}")]
    Io(String),
}

/// Internal enum for `write_step_debug` describing the terminal
/// outcome of one step. Success outcome carries the `RunStepReport` so
/// debug JSON can distinguish `Ok` vs `Skipped` vs `ExpandedSubflow`;
/// failure carries the `RunError`.
pub(crate) enum StepOutcome<'a> {
    Ok(&'a RunStepReport),
    Failed(&'a RunError),
}

/// Say which step failed, in the failure itself: a consumer reading the
/// error alone once put an `eraseText` failure on `hideKeyboard`. Only
/// `Sdk` failures carry a message to write into; the authoring errors name
/// their own cause. Steps that recurse do not attribute — their inner step
/// already did, and `step 5 (runFlow): step 3 (tapOn)` names one that did
/// not fail.
pub(crate) fn attribute_to_step(err: RunError, idx: usize, step: &Step, verb: &str) -> RunError {
    if recurses_into_steps(step) {
        return err;
    }
    match err {
        RunError::Sdk(mut f) => {
            f.message = format!("step {idx} ({verb}): {}", f.message);
            RunError::Sdk(f)
        }
        other => other,
    }
}

/// Say so, before doing anything, when a verb was handed a selector
/// spelling it does not read.
///
/// Otherwise the tree finds nothing for pixels, a locale map or a
/// coordinate, and the target reads as absent. `selector_support` says
/// which slot reads which form.
///
/// Only a form standing on its own. A `fallback:` chain whose readable
/// layers match is a working flow, and refusing it because a later
/// layer names something unreadable would break flows that never
/// needed that layer.
pub(crate) fn refuse_what_this_verb_cannot_read(step: &Step) -> Result<(), RunError> {
    for (slot, selector) in crate::selector_support::slot_selectors(step) {
        let Some(form) = crate::selector_support::standalone_unreadable(selector) else {
            continue;
        };
        if let crate::selector_support::Support::Refused(why) =
            crate::selector_support::support(slot, form)
        {
            return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!(
                    "{}: `{}` is not read from the accessibility tree, and this verb \
                     does not read it. {why}.",
                    summarize_step_verb(step),
                    form.as_written(),
                ),
                selector: Some(selector.clone()),
                ..FailureInit::caused_by(smix_sdk::Cause::Flow)
            })));
        }
    }
    Ok(())
}

/// A box as one line: corner, then size, one decimal.
pub(crate) fn describe_box(r: smix_sdk::Rect) -> String {
    format!("x={:.1} y={:.1} w={:.1} h={:.1}", r.x, r.y, r.w, r.h)
}

pub(crate) fn summarize_step_verb(step: &Step) -> String {
    if let Step::UntilEffect(crate::UntilEffectArgs { action: inner, .. }) | Step::Optional(inner) =
        step
    {
        return summarize_step_verb(inner);
    }
    match step {
        Step::UntilEffect(..) | Step::Optional(_) => unreachable!("answered above"),
        Step::SwipeOver(..) => "swipe",
        Step::Pinch(..) => "pinch",
        Step::Drag(..) => "drag",
        Step::HoverOn(..) => "hoverOn",
        Step::HoverAway => "hoverAway",
        Step::RightClickOn(..) => "rightClickOn",
        Step::MouseWheel(..) => "mouseWheel",
        Step::MouseDrag(..) => "mouseDrag",
        Step::SetWindowSize(..) => "setWindowSize",
        Step::LaunchApp(..) => "launchApp",
        Step::StopApp => "stopApp",
        Step::ClearAppData(..) => "clearAppData",
        Step::ResetAppData(..) => "resetAppData",
        Step::ClearUserDefaults(..) => "clearUserDefaults",
        Step::AssertCondition(..) => "assertCondition",
        Step::ExtractWithAI(..) => "extractWithAI",
        Step::KillApp(..) => "killApp",
        Step::TapOn(..) => "tapOn",
        Step::TapAtPoint(..) => "tapAtPoint",
        Step::DoubleTapOn(..) => "doubleTapOn",
        Step::RepeatTap(..) => "repeatTap",
        Step::LongPressOn(..) => "longPressOn",
        Step::InputText(_) => "inputText",
        Step::InputSecret(..) => "inputText",
        Step::InputTextInto(..) => "inputText",
        Step::SetText(..) => "inputText",
        Step::EraseText(_) => "eraseText",
        Step::ClearState(..) => "clearState",
        Step::ClearKeychain => "clearKeychain",
        Step::HideKeyboard => "hideKeyboard",
        Step::PressKey(_) | Step::PressKeyCombo(_) => "pressKey",
        Step::Back(_) => "back",
        Step::Scroll => "scroll",
        Step::ScrollUntilVisible(..) => "scrollUntilVisible",
        Step::Swipe(..) => "swipe",
        Step::AssertVisible(..) => "assertVisible",
        Step::AssertNotVisible(..) => "assertNotVisible",
        Step::AssertTrue(..) => "assertTrue",
        Step::AssertScreenshot(..) => "assertScreenshot",
        Step::ExpectSignal(..) => "expectSignal",
        Step::ExpectSignals(..) => "expectSignals",
        Step::ExpectLogClean => "expectLogClean",
        Step::Fixture(..) => "fixture",
        Step::WaitForAnimationToEnd(..) => "waitForAnimationToEnd",
        Step::ExtendedWaitUntil(..) | Step::ExtendedWaitUntilShown(..) => "extendedWaitUntil",
        Step::Stays(..) => "stays",
        Step::TakeScreenshot(..) => "takeScreenshot",
        Step::OpenLink(_) => "openLink",
        Step::SendPush(_) => "sendPush",
        Step::CopyTextFrom(..) => "copyTextFrom",
        Step::RememberBounds(..) => "rememberBounds",
        Step::AssertBoundsUnchanged(..) => "assertBoundsUnchanged",
        Step::AssertVideo(crate::AssertVideoArgs { playing: true, .. }) => "assertVideoPlaying",
        Step::AssertVideo(..) => "assertVideoFrozen",
        Step::NeverVisible(..) => "neverVisible",
        Step::PasteText(..) => "pasteText",
        Step::SetClipboard(_) => "setClipboard",
        Step::Travel(..) => "travel",
        Step::SetLocation(..) => "setLocation",
        Step::ClearLocation => "clearLocation",
        Step::SetPermissions(..) => "setPermissions",
        Step::SetOrientation(..) => "setOrientation",
        Step::SetPosture(..) => "setPosture",
        Step::SetEnvironment(..) => "setEnvironment",
        Step::RotateCrown(..) => "rotateCrown",
        Step::AddMedia(..) => "addMedia",
        Step::StartRecording(..) => "startRecording",
        Step::StopRecording => "stopRecording",
        Step::WebViewEval(..) => "webViewEval",
        Step::Repeat(..) => "repeat",
        Step::Retry(..) => "retry",
        Step::RunFlow(_) => "runFlow",
        Step::RunFlowInline(..) => "runFlowInline",
        Step::RunFlowConditional(..) => "runFlowConditional",
        Step::RunScript(..) => "runScript",
        Step::EvalScript(..) => "evalScript",
    }
    .to_string()
}

/// `RunError` → short kind tag for debug JSON.
pub(crate) fn failure_kind(err: &RunError) -> String {
    match err {
        RunError::Sdk(f) => format!("{:?}", f.code),
        RunError::Parse(_) => "Parse".into(),
        RunError::UnknownDirection(_) => "UnknownDirection".into(),
        RunError::RunFlowCycle(_) => "RunFlowCycle".into(),
        RunError::Io(_) => "Io".into(),
    }
}

/// Is this a wait/find timeout worth capturing a screenshot for?
/// Currently only `FailureCode::Timeout` triggers the
/// unconditional dump; other failure codes (e.g. `NotVisible`,
/// `ElementNotFound`) already emit rich context and don't benefit from
/// the visual capture.
pub(crate) fn is_timeout_error(err: &RunError) -> bool {
    matches!(err, RunError::Sdk(f) if matches!(f.code, FailureCode::Timeout))
}

/// Merge the `capture_timeout_dump` sink paths into the
/// failure's existing hint. If the capture failed entirely (returned
/// `None`) the failure is returned unchanged.
pub(crate) fn annotate_timeout_error(err: RunError, capture_hint: Option<String>) -> RunError {
    let Some(hint_suffix) = capture_hint else {
        return err;
    };
    match err {
        RunError::Sdk(mut f) => {
            let capture_line = format!("timeout capture: {hint_suffix}");
            f.hint = Some(match f.hint.take() {
                Some(existing) => format!("{existing}\n{capture_line}"),
                None => capture_line,
            });
            RunError::Sdk(f)
        }
        other => other,
    }
}

#[cfg(test)]
mod step_attribution_tests {
    use super::*;

    fn sdk_failure(message: &str) -> RunError {
        RunError::Sdk(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::NotVisible),
            message: message.into(),
            ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
        }))
    }

    #[test]
    fn a_failure_says_which_step_and_which_verb() {
        let step = Step::Back(Default::default());
        let err = attribute_to_step(sdk_failure("not visible — { id=\"x\" }"), 3, &step, "back");
        let RunError::Sdk(f) = err else {
            panic!("the variant must be preserved");
        };
        assert!(
            f.message.starts_with("step 3 (back): "),
            "got {}",
            f.message
        );
        assert!(
            f.message.contains("not visible"),
            "the original message must survive: {}",
            f.message
        );
    }

    #[test]
    fn a_subflow_step_does_not_attribute_over_its_inner_step() {
        // The inner loop already named the step that failed. Naming the
        // runFlow as well would produce `step 5 (runFlow): step 3
        // (tapOn): …` and point at a step that did nothing wrong.
        let inner = sdk_failure("step 3 (tapOn): not visible");
        let step = Step::RunFlow("sub.yaml".into());
        let RunError::Sdk(f) = attribute_to_step(inner, 5, &step, "runFlow") else {
            panic!("the variant must be preserved");
        };
        assert_eq!(f.message, "step 3 (tapOn): not visible");
    }

    #[test]
    fn a_message_that_happens_to_begin_with_step_is_still_attributed() {
        // The rule is which step kind it is, not what the text looks
        // like. An app whose own copy starts with "step " must not
        // silently lose its attribution.
        let step = Step::Back(Default::default());
        let RunError::Sdk(f) =
            attribute_to_step(sdk_failure("step counter not visible"), 7, &step, "back")
        else {
            panic!("the variant must be preserved");
        };
        assert_eq!(f.message, "step 7 (back): step counter not visible");
    }

    fn back_failure(code: FailureCode) -> Result<RunStepReport, RunError> {
        Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
            code: Some(code),
            message: "back".into(),
            ..FailureInit::caused_by(code.usual_cause())
        })))
    }

    #[test]
    fn an_optional_back_skips_a_screen_that_never_moved_and_nothing_else() {
        let optional = crate::BlockOptions {
            label: None,
            optional: true,
        };
        assert!(matches!(
            block_outcome("back", &optional, back_failure(FailureCode::Timeout)),
            Ok(RunStepReport::Skipped { .. })
        ));
        // smix could not read what the key did: not a judgement to skip
        assert!(block_outcome("back", &optional, back_failure(FailureCode::DriverError)).is_err());
        assert!(
            block_outcome(
                "back",
                &crate::BlockOptions::default(),
                back_failure(FailureCode::Timeout)
            )
            .is_err()
        );
    }

    #[test]
    fn a_step_that_set_something_writes_what_read_back_into_its_record() {
        let read = crate::SettingReadBack {
            setting: "textSize".into(),
            not_verified: Some(smix_driver::looked::Unverified::differs(
                smix_sdk::Cause::Device,
                smix_runner_wire::ReadValue::word("1.0"),
                "textSize was set to \"1.15\" and reads back \"1.0\"",
            )),
        };
        let mut record = serde_json::json!({});
        RunStepReport::Set(vec![read.clone()]).write_into(&mut record);
        assert_eq!(record["outcome"], "ok");
        assert_eq!(record["readBack"], serde_json::json!([read.to_json()]));
        assert_eq!(record["readBack"][0]["verified"], false);

        let mut other = serde_json::json!({});
        RunStepReport::Ok.write_into(&mut other);
        assert!(other.get("readBack").is_none(), "{other}");
    }

    #[test]
    fn an_authoring_error_is_left_alone() {
        // It names its own cause and carries no message field to write
        // into; the stderr line gives it its step.
        let step = Step::Back(Default::default());
        let err = attribute_to_step(
            RunError::UnknownDirection("nope".into()),
            2,
            &step,
            "scrollUntilVisible",
        );
        assert!(matches!(err, RunError::UnknownDirection(k) if k == "nope"));
    }
}
