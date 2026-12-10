//! The names a flow attempt is recorded under, for `smix diagnostic dump`.

use smix_adapter_maestro::StoppedAt;

/// The status and the error class of an attempt that exited with `code`,
/// and stopped at `stopped` when it never reached a step.
pub(super) fn status(code: u8, stopped: Option<StoppedAt>) -> (String, Option<String>) {
    let class = match code {
        0 => return ("ok".to_string(), None),
        1 => class_of_exit_1(stopped).to_string(),
        3 => "EXPECTATION_FAILURE".to_string(),
        4 => "PARSE_ERROR".to_string(),
        6 => "RUNNER_UNREACHABLE".to_string(),
        130 | 143 => return ("interrupted".to_string(), Some("SIGNAL".to_string())),
        n => format!("EXIT_{n}"),
    };
    ("error".to_string(), Some(class))
}

/// Exit 1 is the code of a file that could not be read and of a runner
/// that answered and was not driven: the class says which, from where
/// the run stopped.
fn class_of_exit_1(stopped: Option<StoppedAt>) -> &'static str {
    match stopped {
        // the flow file, or a file a step names once the steps run
        Some(StoppedAt::ReadingTheFlow) | None => "FLOW_IO_ERROR",
        // the port reaches another device, or the runner opened no session
        Some(StoppedAt::ReachingTheRunner | StoppedAt::OpeningTheSession) => "RUNNER_REFUSED",
        // nothing there exits 1: the number alone is all that is known
        Some(StoppedAt::PreparingTheDevice) => "EXIT_1",
    }
}
