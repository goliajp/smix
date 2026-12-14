//! A failure built from several failed steps: whose it is, is the first
//! failed step's, and every step keeps its own cause in `steps`.

use crate::CliError;
use smix_error::Cause;

/// One failed step: its name, whose failure it is, and its own sentence.
#[derive(Debug)]
pub(crate) struct FailedStep {
    pub(crate) step: &'static str,
    pub(crate) cause: Cause,
    pub(crate) message: String,
}

/// The `steps` field: one `{step, cause, message}` a failed step, in the
/// order the steps ran.
pub(crate) fn listed(steps: &[FailedStep]) -> serde_json::Map<String, serde_json::Value> {
    let listed: Vec<serde_json::Value> = steps
        .iter()
        .map(|s| {
            serde_json::json!({
                "step": s.step,
                "cause": s.cause.as_str(),
                "message": s.message,
            })
        })
        .collect();
    crate::outcome::fields!({ "steps": listed })
}

impl CliError {
    /// This failure with `steps` beside it: a failure built from several
    /// failed steps is the first one's, and each keeps its own cause there.
    ///
    /// # Panics
    ///
    /// As [`CliError::beside`].
    pub(crate) fn with_steps(self, steps: &[FailedStep]) -> Self {
        self.beside(listed(steps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps() -> Vec<FailedStep> {
        vec![
            FailedStep {
                step: "capture",
                cause: Cause::Flow,
                message: "capture: no http".into(),
            },
            FailedStep {
                step: "shutdown",
                cause: Cause::Unknown,
                message: "shutdown: refused".into(),
            },
        ]
    }

    #[test]
    fn a_failure_of_several_steps_keeps_its_cause_its_sentence_and_each_step() {
        for (error, cause) in [
            (CliError::said(Cause::Flow, "both"), Cause::Flow),
            (CliError::unjudged("a typed reason", "both"), Cause::Unknown),
        ] {
            let listed = error.with_steps(&steps());
            assert_eq!(listed.whose(), cause);
            assert_eq!(listed.to_string(), "both");
            let (_, failure) = listed.exit();
            let failure = failure.expect("a failure");
            assert_eq!(failure.cause(), cause);
            assert_eq!(failure.message(), "both");
        }
    }
}
