//! Whose failure a runner call that did not come back is, and whether it is
//! the one failure a command exits 6 for.
//!
//! `RunnerTransportError` is `#[non_exhaustive]` and defined in another
//! crate, so a match over it needs a wildcard arm whatever it names. Each
//! match here names every variant there is today; the wildcard arm only
//! catches a variant added later, and says what that one is taken for.

use crate::*;
use smix_error::Cause;

/// The code for a runner that could not snapshot the app, by the cause it
/// read from `XCUIApplication.state`: the app gone, or not in front, is a
/// fact about the app; any other category, known or not, is the reading
/// failing.
pub(crate) fn code_for_unavailable(category: Option<&str>) -> FailureCode {
    match category {
        Some("not-running" | "crashed-during-init") => FailureCode::AppNotRunning,
        Some("in-background") => FailureCode::AppNotInForeground,
        _ => FailureCode::DriverError,
    }
}

/// Whose failure a runner call that did not come back is, as far as the
/// error itself says. Nothing answering the port, a runner that refused or
/// reset the connection, one found gone after it had answered, and a wait
/// this side gave up on are the machine's; a step too long for one request
/// is the flow's; a runner that closed the connection with no answer or
/// named a refusal does not say whose.
pub fn transport_cause(e: &RunnerTransportError) -> Cause {
    match e {
        RunnerTransportError::Unreachable { .. } | RunnerTransportError::RunnerDied { .. } => {
            Cause::Host
        }
        RunnerTransportError::FetchFailed { source, .. } => {
            if source.is_connect() || e.the_runner_reset_the_connection() {
                Cause::Host
            } else {
                FailureCode::DriverError.usual_cause()
            }
        }
        RunnerTransportError::OutlastsTheRunner { .. } => Cause::Flow,
        // a read this side stopped waiting for, every try it is allowed
        RunnerTransportError::NoAnswerWithin { .. } => Cause::Host,
        RunnerTransportError::SentWithoutAnswer { .. } => {
            if e.unanswered_because_the_host_stopped_waiting() == Some(true)
                || e.the_runner_reset_the_connection()
            {
                Cause::Host
            } else {
                Cause::Unknown
            }
        }
        RunnerTransportError::RefusedNaming { .. } => Cause::Unknown,
        // the port's owner says no cause of its own; a phone's registry does
        RunnerTransportError::Preflight { source } => {
            source.downcast_ref::<smix_target::Unregistered>().map_or(
                FailureCode::DriverError.usual_cause(),
                smix_target::Unregistered::cause,
            )
        }
        // a refusal that says what it read is the device reporting another
        // state than the one asked for, the orientation of a turn
        RunnerTransportError::Refused { saw: Some(_), .. } => Cause::Device,
        RunnerTransportError::AppUnavailable { category, .. } => {
            code_for_unavailable(category.as_deref()).usual_cause()
        }
        // a body that could not be read and a status nobody named are smix
        // not understanding its own runner
        RunnerTransportError::NonSuccessStatus { .. }
        | RunnerTransportError::NonJsonBody { .. }
        | RunnerTransportError::MalformedBody { .. }
        | RunnerTransportError::Refused { saw: None, .. }
        | RunnerTransportError::RunnerDegraded { .. } => FailureCode::DriverError.usual_cause(),
        // a variant added after this match was written: smix not
        // understanding its own runner, until it is named above
        _ => FailureCode::DriverError.usual_cause(),
    }
}

/// Whether `e` is the runner client saying no runner ever answered on the
/// port. A command exits 6 for it and for [`the_runner_hung_up`].
pub fn no_runner_answered(e: &RunnerTransportError) -> bool {
    match e {
        RunnerTransportError::Unreachable { .. } => true,
        // a runner that answered, took the request, or was not sent it
        RunnerTransportError::FetchFailed { .. }
        | RunnerTransportError::SentWithoutAnswer { .. }
        | RunnerTransportError::OutlastsTheRunner { .. }
        | RunnerTransportError::NoAnswerWithin { .. }
        | RunnerTransportError::NonSuccessStatus { .. }
        | RunnerTransportError::NonJsonBody { .. }
        | RunnerTransportError::MalformedBody { .. }
        | RunnerTransportError::Preflight { .. }
        | RunnerTransportError::Refused { .. }
        | RunnerTransportError::AppUnavailable { .. }
        | RunnerTransportError::RunnerDegraded { .. }
        | RunnerTransportError::RunnerDied { .. }
        | RunnerTransportError::RefusedNaming { .. } => false,
        // a variant added after this match was written is not this one
        // until it is named above
        _ => false,
    }
}

/// Whether `e` is a runner that answered and is gone: it took the request
/// and closed the connection without answering it, or it refused the
/// connection at every try with `/health` not answering healthy (2xx)
/// within a second. A command exits 6 for it as for a port no runner
/// answered on. A wait this side gave up on is not it: the runner may still
/// be working on the request. Nor is a refusal while `/health` still
/// answers healthy: the runner is there.
pub fn the_runner_hung_up(e: &RunnerTransportError) -> bool {
    match e {
        RunnerTransportError::SentWithoutAnswer { .. } => {
            e.unanswered_because_the_host_stopped_waiting() == Some(false)
        }
        RunnerTransportError::RunnerDied { .. } => true,
        // never answered, answered, or not sent: not a runner that left
        // with a request in hand
        RunnerTransportError::Unreachable { .. }
        | RunnerTransportError::FetchFailed { .. }
        | RunnerTransportError::OutlastsTheRunner { .. }
        | RunnerTransportError::NoAnswerWithin { .. }
        | RunnerTransportError::NonSuccessStatus { .. }
        | RunnerTransportError::NonJsonBody { .. }
        | RunnerTransportError::MalformedBody { .. }
        | RunnerTransportError::Preflight { .. }
        | RunnerTransportError::Refused { .. }
        | RunnerTransportError::AppUnavailable { .. }
        | RunnerTransportError::RunnerDegraded { .. }
        | RunnerTransportError::RefusedNaming { .. } => false,
        // a variant added after this match was written exits 1 until it is
        // named above
        _ => false,
    }
}

/// The failure of a runner call, said as `message` with `hint`: whose it
/// is, and the two marks a command reads exit 6 from, all read from `e`.
pub fn runner_call_failure(
    message: String,
    hint: Option<String>,
    e: &RunnerTransportError,
) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message,
        hint,
        no_runner_answered: no_runner_answered(e),
        runner_hung_up: the_runner_hung_up(e),
        ..FailureInit::caused_by(transport_cause(e))
    })
}
