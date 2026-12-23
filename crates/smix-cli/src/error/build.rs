//! How a command builds the error it returns: a failure it names, a runner
//! that never answered or hung up, or a sentence nothing can judge.

use super::CliError;
use crate::not_for_this_kind::{NotForThisKind, Typed};
use crate::outcome::Failure;
use crate::settings_cmd::miss::Miss;
use smix_error::{Cause, FailureCode};

impl CliError {
    /// A refusal of `typed` for the kind of device it was typed for.
    pub(crate) fn not_for_this_kind(typed: Typed, why: impl Into<String>) -> Self {
        CliError::NotForThisKind(NotForThisKind {
            typed,
            why: why.into(),
        })
    }

    /// A failure the command names itself: `said`, and whose it is.
    pub(crate) fn said(cause: Cause, said: impl Into<String>) -> Self {
        let said = said.into();
        CliError::Failed {
            failure: Box::new(Failure::said(cause, FailureCode::DriverError, said.clone())),
            said,
        }
    }

    /// A failure the command names whose reading is `rows`, the settings
    /// that did not read as asked.
    pub(crate) fn missed(cause: Cause, said: impl Into<String>, rows: &[Miss]) -> Self {
        let said = said.into();
        CliError::Failed {
            failure: Box::new(
                Failure::said(cause, FailureCode::DriverError, said.clone()).misses(rows),
            ),
            said,
        }
    }

    /// The rows of the settings that did not read as asked, when this
    /// failure is theirs.
    pub(crate) fn misses(&self) -> &[Miss] {
        match self {
            CliError::Failed { failure, .. } => failure.missed(),
            CliError::Simctl(_)
            | CliError::Registry(_)
            | CliError::DeviceInUse(_)
            | CliError::NotForThisKind(_)
            | CliError::NoRunnerAnswered { .. }
            | CliError::RunnerHungUp { .. }
            | CliError::Unjudged(_) => &[],
        }
    }

    /// This failure, carrying the rows `inner` carries: a sentence built
    /// around a failure keeps what was read.
    pub(crate) fn with_misses_of(self, inner: &CliError) -> Self {
        match self {
            CliError::Failed { said, failure } if !inner.misses().is_empty() => CliError::Failed {
                failure: Box::new(failure.misses(inner.misses())),
                said,
            },
            other => other,
        }
    }

    /// A place of this machine's that could not be found, read or written.
    pub(crate) fn host(said: impl Into<String>) -> Self {
        Self::said(Cause::Host, said)
    }

    /// A runner client's error, said as `said`: the one of a runner that
    /// never answered when the error is that type, and otherwise a failure
    /// of whoever the one translation of a transport error names, with what to look at next.
    pub(crate) fn runner(e: &smix_driver::RunnerTransportError, said: impl Into<String>) -> Self {
        if smix_driver::no_runner_answered(e) {
            Self::no_runner_answered(said)
        } else if smix_driver::the_runner_hung_up(e) {
            Self::hung_up(smix_driver::transport_cause(e), said)
        } else {
            Self::said(smix_driver::transport_cause(e), e.and_what_next(said))
        }
    }

    /// A driver's failure, said as `said` with nothing else of it printed:
    /// the one of a runner that never answered when the driver marked it so.
    pub(crate) fn driver(
        failure: &smix_selector_resolver::failure::ExpectationFailure,
        said: impl Into<String>,
    ) -> Self {
        if failure.no_runner_answered {
            Self::no_runner_answered(said)
        } else if failure.runner_hung_up {
            Self::hung_up(failure.cause, said)
        } else {
            Self::said(failure.cause, said)
        }
    }

    /// No runner answered on the port, said as `said`.
    pub(crate) fn no_runner_answered(said: impl Into<String>) -> Self {
        let said = said.into();
        CliError::NoRunnerAnswered {
            failure: Box::new(Failure::said(
                crate::runner_target::unanswered::CAUSE,
                FailureCode::DriverError,
                said.clone(),
            )),
            said,
        }
    }

    /// A runner that hung up on the request, said as `said`: the failure of
    /// `cause`, which the transport error named.
    pub(crate) fn hung_up(cause: Cause, said: impl Into<String>) -> Self {
        let said = said.into();
        let failure = Failure::said(cause, FailureCode::DriverError, said.clone());
        CliError::RunnerHungUp {
            failure: Box::new(failure),
            said,
        }
    }

    /// A failure nothing at the place can judge: `lacking` names the
    /// evidence that would say whose it is.
    pub(crate) fn unjudged(lacking: &'static str, said: impl Into<String>) -> Self {
        debug_assert!(!lacking.is_empty(), "what is lacking is named");
        CliError::Unjudged(said.into())
    }

    /// `said` as the failure of `party`, or, when no party is named, a
    /// failure nothing at the place can judge for want of `lacking`.
    pub(crate) fn unjudged_unless(
        lacking: &'static str,
        party: Option<Cause>,
        said: impl Into<String>,
    ) -> Self {
        match party {
            Some(cause) => Self::said(cause, said),
            None => Self::unjudged(lacking, said),
        }
    }
}
