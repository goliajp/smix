//! The code `smix run` exits with, by what stopped it.

use crate::RunError;

/// What `smix run` exits with for a flow file that is wrong, in any way.
const FLOW_INVALID: u8 = 4;

/// The code of a runner that is not there to answer.
const NO_RUNNER: u8 = 6;

/// The exit code for a flow that did not parse: the file is wrong, or it
/// (or a file it names) could not be read.
pub fn parse_error_exit(e: &crate::ParseError) -> u8 {
    if e.flow_is_invalid() { FLOW_INVALID } else { 1 }
}

pub(in crate::entry) fn run_error_to_exit(e: &RunError) -> u8 {
    match e {
        RunError::Parse(e) => parse_error_exit(e),
        RunError::Sdk(f) => step_exit(f),
        RunError::UnknownDirection(_) | RunError::RunFlowCycle(_) => FLOW_INVALID,
        RunError::Io(_) => 1,
    }
}

/// The exit code of a failure met driving the app, in a step or in bringing
/// the app to the foreground before the first: 3, and 6 for a runner that
/// never answered or hung up on the request, read from the failure's marks
/// and not its words.
pub(in crate::entry) fn step_exit(f: &smix_sdk::ExpectationFailure) -> u8 {
    if f.no_runner_answered || f.runner_hung_up {
        NO_RUNNER
    } else {
        3
    }
}

/// The exit code of a run stopped before it had a runner to drive through:
/// 6 when no runner answered on the port or the runner hung up on the
/// request, 1 for a port that reaches another device and for a runner that
/// answered and opened no session.
pub(in crate::entry) fn exit_with_no_session(e: &smix_sdk::ExpectationFailure) -> u8 {
    if e.no_runner_answered || e.runner_hung_up {
        NO_RUNNER
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_sdk::{ExpectationFailure, FailureInit};

    /// The exit code is how a script tells a flow file that is wrong from a
    /// step that failed on the device: 4 is the file, whichever way it is
    /// wrong, 3 the step, 1 a file that could not be read, 6 a runner that
    /// never answered or hung up on the step.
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
            (
                RunError::Sdk(ExpectationFailure::new(FailureInit {
                    no_runner_answered: true,
                    ..FailureInit::caused_by(smix_sdk::Cause::Host)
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
