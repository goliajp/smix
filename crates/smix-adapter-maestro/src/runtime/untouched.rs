//! What an `optional` tap, double tap or long press does with a touch that
//! was never sent: it is skipped, saying what kept the touch off. Anything
//! else fails the step: a screen that was not read, a device or runner that
//! failed, and a touch that went in.

use serde_json::{Value, json};
use smix_driver::poll::Budget;
use smix_sdk::{FailureCode, Selector, WhyUntouched, describe_selector};

use super::{Adapter, RunError, RunStepReport};
use crate::AppLike;

/// How long a step that read a screen without the app looks again, whatever
/// its own bound: as long as a condition does.
const READ_AGAIN_FOR: std::time::Duration = std::time::Duration::from_secs(3);

/// One element a skipped step did not touch, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UntouchedTarget {
    /// The selector, in a failure's words.
    pub selector: String,
    /// What kept the touch from being sent.
    pub why: WhyUntouched,
    /// What covers the element, when that is why and it is known.
    pub by: Option<String>,
}

impl UntouchedTarget {
    /// What kept the touch off, in words.
    fn said(&self) -> String {
        match (self.why, &self.by) {
            (WhyUntouched::NotThere, _) => "element not found".into(),
            (WhyUntouched::OffScreen, _) => "element off the screen".into(),
            (WhyUntouched::Covered, Some(by)) => format!("element covered by {by}"),
            (WhyUntouched::Covered, None) => "element covered".into(),
            (WhyUntouched::StillMoving, _) => "element still moving when the time ran out".into(),
            (WhyUntouched::OutOfReach, _) => "no touch reaches the element".into(),
        }
    }

    /// The wire spelling. `by` is there only when something is named.
    pub(crate) fn to_json(&self) -> Value {
        let mut said = json!({ "selector": self.selector, "why": self.why.as_str() });
        if let Some(by) = &self.by {
            said["by"] = json!(by);
        }
        said
    }
}

/// Whether `done` ended on a screen that did not hold the app.
fn read_no_app(done: &Result<RunStepReport, RunError>) -> bool {
    matches!(done, Err(RunError::Sdk(e)) if e.read_no_app())
}

/// `step` looking for its element for `ms`; `None` for one that touches no
/// element it looked for.
fn looking_for(step: &crate::Step, ms: u64) -> Option<crate::Step> {
    let mut step = step.clone();
    match &mut step {
        crate::Step::TapOn(a) => a.timeout_ms = Some(ms),
        crate::Step::DoubleTapOn(a) => a.timeout_ms = Some(ms),
        crate::Step::RepeatTap(a) => a.timeout_ms = Some(ms),
        crate::Step::LongPressOn(a) => a.timeout_ms = Some(ms),
        _ => return None,
    }
    Some(step)
}

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// What a touch on `selector` makes of its step, `verb` being how the
    /// step names itself.
    pub(crate) async fn touched_or_skipped(
        &self,
        verb: &str,
        selector: &Selector,
        optional: bool,
        done: Result<(), RunError>,
    ) -> Result<RunStepReport, RunError> {
        let failure = match done {
            Ok(()) => return Ok(RunStepReport::Ok),
            Err(RunError::Sdk(failure)) => failure,
            Err(other) => return Err(other),
        };
        // words read in several places name none to touch
        if optional
            && failure.code == FailureCode::Ambiguous
            && matches!(selector, Selector::OcrText { .. })
        {
            return Ok(RunStepReport::skipped(format!(
                "optional {verb}: {}; skipped",
                failure.message
            )));
        }
        let Some(mut found) = failure.untouched.clone().filter(|_| optional) else {
            return Err(RunError::Sdk(failure));
        };
        // a runner that taps by id says only that no touch reaches it
        if found.why == WhyUntouched::OutOfReach
            && let Ok(tree) = self.app.tree().await
            && let Some(known) = smix_driver::what_keeps_a_touch_off(&tree, selector)
        {
            found = known;
        }
        // a point beside an anchor is not in the tree, its anchor may be
        if found.why == WhyUntouched::NotThere
            && let Selector::AnchorRelative { anchor, .. } = selector
            && let Ok(tree) = self.app.tree().await
            && let Some(known) = smix_driver::what_keeps_a_touch_off(&tree, anchor)
            && known.why == WhyUntouched::OffScreen
        {
            found = known;
        }
        let target = UntouchedTarget {
            selector: describe_selector(selector),
            why: found.why,
            by: found.by,
        };
        Ok(RunStepReport::Skipped {
            reason: format!(
                "optional {verb}: {} ({}); skipped",
                target.said(),
                target.selector
            ),
            typed: None,
            untouched: vec![target],
        })
    }

    /// Run a step; and a tap, double tap, long press or burst again while the
    /// screen it read did not hold the app, until [`READ_AGAIN_FOR`] since it
    /// began: such a look says nothing of the element, and nothing was
    /// touched. A step that looked that long already is not run again.
    pub(crate) async fn do_step(
        &mut self,
        step: &crate::Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        let budget = Budget::new(READ_AGAIN_FOR);
        let walked = self.chains_walked.len();
        let mut done = self.run_step(step, warnings).await;
        while read_no_app(&done) && !budget.left().is_zero() && looking_for(step, 0).is_some() {
            self.chains_walked.truncate(walked);
            tokio::time::sleep(budget.pause_within()).await;
            let left = u64::try_from(budget.left().as_millis()).unwrap_or(u64::MAX);
            let Some(again) = looking_for(step, left) else {
                break;
            };
            done = self.run_step(&again, warnings).await;
        }
        done
    }
}
