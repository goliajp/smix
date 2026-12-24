//! How long a run took: before the first step, each step and the parts of
//! it the driver marked, the sub-steps under the step that ran them, and
//! after the last step.

use serde_json::{Value, json};
use smix_driver::looked::Unverified;
use smix_driver::phases::Phase;
use smix_runner_wire::{LAST_READS, READ, READ_OUTCOME, ReadOutcome, typed::TypedRead};
use smix_sdk::{Cause, FailureCode};

/// One step's time, with the steps it ran under it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct StepTiming {
    /// The step's number in the run, as the `STEP n:` lines count. `None`
    /// for a step inside `repeat`, `retry` or an inline `runFlow`, which
    /// those lines do not number.
    pub index: Option<usize>,
    /// What the step was, as the `STEP n:` lines say it.
    pub summary: String,
    /// `ok`, `skipped`, `expanded-subflow` or `failed`.
    pub verdict: &'static str,
    /// Milliseconds from the step starting to its answer.
    pub wall_ms: u64,
    /// The parts of the step the driver marked, in the order they ended.
    pub phases: Vec<Phase>,
    /// The steps this one ran: a `runFlow`'s, a `repeat`'s.
    pub steps: Vec<StepTiming>,
    /// What the step set and whether each read back; empty for a step
    /// that sets nothing.
    pub read_back: Vec<SettingReadBack>,
    /// What the typed field read, when the step carries that reading.
    pub typed: Option<TypedRead>,
    /// What a step that acts on the app read back of what it did, and for
    /// a step that failed on a read-back, the read that failed it.
    pub read: Option<StepRead>,
    typed_skip_reason: Option<String>,
    /// What an optional touch was kept from, when that skipped the step.
    untouched: Vec<crate::UntouchedTarget>,
    /// The code and cause of a failure that a read-back decided.
    failed_by: Option<(FailureCode, Cause)>,
}

/// What a step read back of what it did to the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepRead {
    /// The outcome when the act did not read back as done.
    pub not_verified: Option<Unverified>,
}

impl StepRead {
    /// The wire spelling, written into a step's entry.
    pub(crate) fn write_into(&self, entry: &mut Value) {
        write_read(entry, self.not_verified.as_ref());
    }
}

/// What a step that failed read back: the read that failed it, if one did,
/// and each setting it set before it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadFailed {
    pub(crate) read: Option<Unverified>,
    pub(crate) rows: Vec<SettingReadBack>,
}

impl ReadFailed {
    /// Write what was read into a failure's object.
    pub(crate) fn write_into(&self, failure: &mut Value) {
        if let Some(read) = &self.read {
            write_read(failure, Some(read));
        }
        if !self.rows.is_empty() {
            failure["readBack"] = read_back_json(&self.rows);
        }
    }
}

/// One setting a step set, and whether it read back as asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingReadBack {
    /// The setting, as the flow names it.
    pub setting: String,
    /// The outcome when the setting did not read back as asked.
    pub not_verified: Option<Unverified>,
}

impl SettingReadBack {
    /// Whether the setting read back as asked.
    #[must_use]
    pub fn verified(&self) -> bool {
        self.not_verified.is_none()
    }

    /// Why the setting did not read back as asked.
    #[must_use]
    pub fn why(&self) -> Option<&str> {
        self.not_verified.as_ref().map(Unverified::why)
    }

    /// What reading the setting could establish.
    #[must_use]
    pub fn read_outcome(&self) -> ReadOutcome {
        self.not_verified
            .as_ref()
            .map_or(ReadOutcome::Matched, Unverified::read_outcome)
    }

    /// The wire spelling: `read` beside a value read otherwise,
    /// `lastReads` beside a value still changing at the bound.
    pub fn to_json(&self) -> Value {
        let mut entry = json!({ "setting": self.setting });
        write_read(&mut entry, self.not_verified.as_ref());
        entry
    }
}

/// Whether a read-back read as asked, why not, and what it read, under the
/// names every surface uses.
pub(crate) fn write_read(entry: &mut Value, not_verified: Option<&Unverified>) {
    entry["verified"] = json!(not_verified.is_none());
    entry["why"] = json!(not_verified.map(Unverified::why));
    entry[READ_OUTCOME] =
        json!(not_verified.map_or(ReadOutcome::Matched, Unverified::read_outcome));
    if let Some(read) = not_verified.and_then(Unverified::read) {
        entry[READ] = json!(read);
    }
    if let Some(last_reads) = not_verified.and_then(Unverified::last_reads) {
        entry[LAST_READS] = json!(last_reads);
    }
}

/// `readBack` for a step's entry: one object for each setting it set.
pub(crate) fn read_back_json(read: &[SettingReadBack]) -> Value {
    read.iter().map(SettingReadBack::to_json).collect()
}

/// A typing result's fields, shared by step records, timing and failures.
pub(crate) fn write_typing_read(entry: &mut Value, read: &TypedRead, include_read: bool) {
    entry[READ_OUTCOME] = json!(read.read_outcome());
    entry["before"] = json!(read.before());
    entry["after"] = json!(read.remains().or(read.after()));
    entry["identifiedBy"] = json!(read.identified_by());
    entry["why"] = json!(read.why());
    if let Some(judged) = read.focus_judged() {
        entry["focusJudged"] = json!(judged);
    }
    if let Some(by) = read.cleared_by() {
        entry["clearedBy"] = json!(by);
    }
    if let Some(last_reads) = read.last_reads() {
        entry[LAST_READS] = json!(last_reads);
    }
    if include_read && let Some(value) = read.read_value() {
        entry[READ] = json!(value);
    }
}

impl StepTiming {
    /// A step that ended with `result`: its verdict and what it read back
    /// are taken from there, or for a step that failed on a read-back, from
    /// `failed`.
    pub(crate) fn of(
        index: Option<usize>,
        summary: String,
        result: &Result<crate::RunStepReport, crate::RunError>,
        failed: Option<ReadFailed>,
        wall_ms: u64,
        phases: Vec<Phase>,
        steps: Vec<StepTiming>,
    ) -> Self {
        let (verdict, read_back, typed, read) = match (result, failed) {
            (Ok(report), _) => (
                report.verdict(),
                report.read_back().to_vec(),
                report.typed().cloned(),
                report.read().cloned(),
            ),
            (Err(_), Some(failed)) => (
                "failed",
                failed.rows,
                None,
                failed.read.map(|read| StepRead {
                    not_verified: Some(read),
                }),
            ),
            (Err(_), None) => ("failed", Vec::new(), None, None),
        };
        let failed_by = match result {
            Err(crate::RunError::Sdk(f)) if read.is_some() => Some((f.code, f.cause)),
            _ => None,
        };
        let typed_skip_reason = match result {
            Ok(crate::RunStepReport::Skipped {
                reason,
                typed: Some(_),
                ..
            }) => Some(reason.clone()),
            _ => None,
        };
        let untouched = result
            .as_ref()
            .map_or_else(|_| Vec::new(), |report| report.untouched().to_vec());
        Self {
            index,
            summary,
            verdict,
            wall_ms,
            phases,
            steps,
            read_back,
            typed,
            read,
            typed_skip_reason,
            untouched,
            failed_by,
        }
    }

    /// What failed the step, when a read-back did, and the settings it set
    /// before it failed: the deepest step that failed, for a step that ran
    /// others.
    pub(crate) fn read_failed(&self) -> Option<ReadFailed> {
        if self.verdict != "failed" {
            return None;
        }
        if let Some(inner) = self.steps.last().and_then(StepTiming::read_failed) {
            return Some(inner);
        }
        let read = self
            .read
            .as_ref()
            .and_then(|read| read.not_verified.clone());
        if read.is_none() && self.read_back.is_empty() {
            return None;
        }
        Some(ReadFailed {
            read,
            rows: self.read_back.clone(),
        })
    }

    /// The wire spelling, the same in `--json` and `run-summary.json`.
    /// `readBack` is there only for a step that set something.
    pub fn to_json(&self) -> Value {
        let mut entry = self.entry_json();
        if !self.read_back.is_empty() {
            entry["readBack"] = read_back_json(&self.read_back);
        }
        if let Some(read) = &self.typed {
            write_typing_read(&mut entry, read, self.typed_skip_reason.is_some());
        }
        if let Some(reason) = &self.typed_skip_reason {
            entry["reason"] = json!(reason);
        }
        write_untouched(&mut entry, &self.untouched);
        if let Some(read) = &self.read {
            read.write_into(&mut entry);
        }
        if let Some((code, cause)) = self.failed_by {
            entry["code"] = json!(code.as_str());
            entry["cause"] = json!(cause.as_str());
        }
        entry
    }

    fn entry_json(&self) -> Value {
        json!({
            "index": self.index,
            "summary": self.summary,
            "verdict": self.verdict,
            "wallMs": self.wall_ms,
            "phases": self.phases.iter().map(|p| json!({
                "name": p.name,
                "startMs": p.start_ms,
                "ms": p.ms,
            })).collect::<Vec<_>>(),
            "steps": self.steps.iter().map(StepTiming::to_json).collect::<Vec<_>>(),
        })
    }
}

/// `untouched`, there only for a step skipped because no touch was sent.
pub(crate) fn write_untouched(entry: &mut Value, untouched: &[crate::UntouchedTarget]) {
    if !untouched.is_empty() {
        entry["untouched"] = untouched
            .iter()
            .map(crate::UntouchedTarget::to_json)
            .collect();
    }
}

/// A whole flow's time.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RunTiming {
    /// From the command starting on this flow to its result being written.
    pub total_ms: u64,
    /// Before the first step: parsing, finding the runner, opening the
    /// session, quieting animations.
    pub setup_ms: u64,
    /// After the last step: closing the session, putting animations back.
    pub teardown_ms: u64,
    /// The flow's own steps; each holds the steps it ran.
    pub steps: Vec<StepTiming>,
}

impl RunTiming {
    /// The wire spelling. `stepsMs` is the flow's own steps added up; what
    /// `totalMs` holds beyond setup, steps and teardown is time between
    /// steps.
    pub fn to_json(&self) -> Value {
        json!({
            "totalMs": self.total_ms,
            "setupMs": self.setup_ms,
            "stepsMs": self.steps.iter().map(|s| s.wall_ms).sum::<u64>(),
            "teardownMs": self.teardown_ms,
            "steps": self.steps.iter().map(StepTiming::to_json).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_read_back_has_the_same_wire_fields_for_each_outcome() {
        use smix_runner_wire::ReadValue;
        let base = ["setting", "verified", "why", READ_OUTCOME];
        let cases = [
            (None, "matched", vec![]),
            (
                Some(Unverified::differs(
                    smix_sdk::Cause::Device,
                    ReadValue::word("1.0"),
                    "read 1.0",
                )),
                "differs",
                vec![READ],
            ),
            (Some(Unverified::unread("could not read")), "unread", vec![]),
            (
                Some(Unverified::still_changing(
                    "still changing",
                    ReadValue::word("1.0"),
                    ReadValue::word("1.15"),
                )),
                "unread",
                vec![LAST_READS],
            ),
        ];
        let mut walked = 0;
        for (not_verified, outcome, extra) in cases {
            let read = SettingReadBack {
                setting: "textSize".into(),
                not_verified,
            };
            let entry = read.to_json();
            let keys: Vec<&str> = entry
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            let mut want: Vec<&str> = base.iter().copied().chain(extra).collect();
            let mut got = keys.clone();
            want.sort_unstable();
            got.sort_unstable();
            assert_eq!(got, want, "{entry}");
            assert_eq!(entry[READ_OUTCOME], outcome, "{entry}");
            assert_eq!(entry["verified"], read.verified(), "{entry}");
            assert_eq!(entry["why"], json!(read.why()), "{entry}");
            if let Some(value) = read.not_verified.as_ref().and_then(Unverified::read) {
                assert_eq!(entry[READ], json!(value), "{entry}");
            }
            if read
                .not_verified
                .as_ref()
                .and_then(Unverified::last_reads)
                .is_some()
            {
                assert_eq!(entry[LAST_READS], json!(["1.0", "1.15"]), "{entry}");
            }
            walked += 1;
        }
        assert_eq!(walked, 4);
    }

    fn step(index: Option<usize>, ms: u64, steps: Vec<StepTiming>) -> StepTiming {
        StepTiming {
            index,
            summary: "tapOn".into(),
            verdict: "ok",
            wall_ms: ms,
            phases: Vec::new(),
            steps,
            read_back: Vec::new(),
            typed: None,
            read: None,
            typed_skip_reason: None,
            untouched: Vec::new(),
            failed_by: None,
        }
    }

    #[test]
    fn steps_ms_adds_the_flows_own_steps_and_not_their_children() {
        let t = RunTiming {
            total_ms: 1000,
            setup_ms: 200,
            teardown_ms: 50,
            steps: vec![
                step(Some(1), 300, vec![step(Some(2), 250, vec![])]),
                step(Some(3), 100, vec![]),
            ],
        };
        let v = t.to_json();
        assert_eq!(v["stepsMs"], 400);
        assert_eq!(v["steps"][0]["steps"][0]["index"], 2);
        assert_eq!(v["steps"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn an_unnumbered_step_says_null_not_zero() {
        assert_eq!(step(None, 5, vec![]).to_json()["index"], Value::Null);
    }
}
