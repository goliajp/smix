//! The names a flow attempt is recorded under, for `smix diagnostic dump`.

use smix_adapter_maestro::StoppedAt;
use smix_target::Unregistered;

/// The status and the error class of an attempt that exited with `code`,
/// stopped at `stopped` when it never reached a step, and was ended by
/// `unregistered` when its phone was taken away under it.
pub(super) fn status(
    code: u8,
    stopped: Option<StoppedAt>,
    unregistered: Option<&Unregistered>,
) -> (String, Option<String>) {
    let class = match code {
        3 if let Some(why) = unregistered => match why {
            Unregistered::Absent { .. } => NOT_REGISTERED,
            Unregistered::Unread { .. } => REGISTRY_UNREADABLE,
        }
        .to_string(),
        0 => return ("ok".to_string(), None),
        1 => class_of_exit_1(stopped).to_string(),
        3 => class_of_exit_3(stopped).to_string(),
        4 => "PARSE_ERROR".to_string(),
        6 => "RUNNER_UNREACHABLE".to_string(),
        130 | 143 => return ("interrupted".to_string(), Some("SIGNAL".to_string())),
        n => format!("EXIT_{n}"),
    };
    ("error".to_string(), Some(class))
}

/// No phone of that identifier is in the registry.
const NOT_REGISTERED: &str = "NOT_REGISTERED";
/// The registry said nothing of the device.
const REGISTRY_UNREADABLE: &str = "REGISTRY_UNREADABLE";

/// Whether no other flow, and no retry, can run on the device either: a
/// phone that is not registered, or a registry that does not say.
pub(super) fn ends_the_batch(outcome: &smix_adapter_maestro::FlowOutcome) -> bool {
    outcome.unregistered.is_some()
        || matches!(
            outcome.stopped,
            Some(StoppedAt::AskingForTheRegistration | StoppedAt::ReadingTheRegistry)
        )
}

/// What a run stopped preparing the device is recorded as, whichever code
/// it exited with: no step ran, so no expectation failed.
const PREPARE_FAILED: &str = "PREPARE_FAILED";

/// Exit 3 is the code of a step whose expectation failed and of a device
/// that could not be made ready before the first step.
fn class_of_exit_3(stopped: Option<StoppedAt>) -> &'static str {
    match stopped {
        Some(StoppedAt::PreparingTheDevice) => PREPARE_FAILED,
        // nothing before the device is prepared exits 3: a step did
        Some(
            StoppedAt::ReadingTheFlow
            | StoppedAt::ReadingTheRegistry
            | StoppedAt::AskingForTheRegistration
            | StoppedAt::AskingSimctl
            | StoppedAt::AskingForTheOptIn
            | StoppedAt::ReachingTheRunner
            | StoppedAt::OpeningTheSession,
        )
        | None => "EXPECTATION_FAILURE",
    }
}

/// Exit 1 is the code of a file that could not be read, of a device whose
/// kind could not be read, of a phone not opted in to what the flow does and
/// of a runner that answered and was not driven: the class says which, from
/// where the run stopped.
fn class_of_exit_1(stopped: Option<StoppedAt>) -> &'static str {
    match stopped {
        // the flow file, or a file a step names once the steps run
        Some(StoppedAt::ReadingTheFlow) | None => "FLOW_IO_ERROR",
        // the registry, or simctl, said nothing of what the device is
        Some(StoppedAt::ReadingTheRegistry) => REGISTRY_UNREADABLE,
        Some(StoppedAt::AskingForTheRegistration) => NOT_REGISTERED,
        Some(StoppedAt::AskingSimctl) => "SIMCTL_UNANSWERED",
        Some(StoppedAt::AskingForTheOptIn) => "OPT_IN_REFUSED",
        // the port reaches another device, or the runner opened no session
        Some(StoppedAt::ReachingTheRunner | StoppedAt::OpeningTheSession) => "RUNNER_REFUSED",
        Some(StoppedAt::PreparingTheDevice) => PREPARE_FAILED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(code: u8, stopped: Option<StoppedAt>) -> Option<String> {
        status(code, stopped, None).1
    }

    #[test]
    fn a_run_stopped_preparing_the_device_with_3_is_not_a_failed_expectation() {
        let prepared = class(3, Some(StoppedAt::PreparingTheDevice));
        assert_eq!(prepared.as_deref(), Some("PREPARE_FAILED"));
        // a step that failed its expectation stopped nowhere before the steps
        assert_eq!(class(3, None).as_deref(), Some("EXPECTATION_FAILURE"));
    }

    #[test]
    fn a_run_stopped_preparing_the_device_with_1_has_the_same_name() {
        let prepared = class(1, Some(StoppedAt::PreparingTheDevice));
        assert_eq!(prepared.as_deref(), Some("PREPARE_FAILED"));
        assert_eq!(class(1, None).as_deref(), Some("FLOW_IO_ERROR"));
    }

    #[test]
    fn a_device_whose_kind_could_not_be_read_is_named_by_what_did_not_answer() {
        let registry = class(1, Some(StoppedAt::ReadingTheRegistry));
        assert_eq!(registry.as_deref(), Some("REGISTRY_UNREADABLE"));
        let simctl = class(1, Some(StoppedAt::AskingSimctl));
        assert_eq!(simctl.as_deref(), Some("SIMCTL_UNANSWERED"));
    }
}
