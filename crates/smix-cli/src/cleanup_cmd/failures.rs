//! What a cleanup could not close or put back: how many, and whose the
//! first one was. A failure built from several takes the cause of the
//! first that failed.

use crate::error::FailedStep;
use smix_adb::forwarding::ReverseError;
use smix_adb::shutdown::{InventoryError, StopError};
use smix_capsule::reconcile::CloseFailure;
use smix_error::Cause;

/// How many failed, and the party of the first (`None` inside when it
/// names none); nothing failed while `first` is `None`.
#[derive(Debug, Default)]
pub(crate) struct Failures {
    count: usize,
    first: Option<Option<Cause>>,
    /// Those added with their own words, in the order they failed.
    steps: Vec<FailedStep>,
}

impl Failures {
    /// One more that failed, for `party`.
    pub(crate) fn add(&mut self, party: Option<Cause>) {
        self.count += 1;
        self.first.get_or_insert(party);
    }

    /// One more that failed, for `party`, kept as a step with `said`.
    pub(crate) fn said(&mut self, step: &'static str, party: Option<Cause>, said: String) {
        self.add(party);
        self.steps.push(FailedStep {
            step,
            // a party nobody named is the unknown cause the failure says
            cause: party.unwrap_or(Cause::Unknown),
            message: said,
        });
    }

    /// Those that failed with their own words.
    pub(crate) fn steps(&self) -> &[FailedStep] {
        &self.steps
    }

    pub(crate) fn count(&self) -> usize {
        self.count
    }

    /// The party of the first that failed; `None` when nothing did.
    pub(crate) fn first(&self) -> Option<Option<Cause>> {
        self.first
    }

    /// These, then `later`'s: the first of these decides when there is one.
    pub(crate) fn then(self, later: Failures) -> Failures {
        let mut steps = self.steps;
        steps.extend(later.steps);
        Failures {
            count: self.count + later.count,
            first: self.first.or(later.first),
            steps,
        }
    }
}

/// Whose failure a close reconcile attempted and did not finish is;
/// nothing when no party is named.
pub(crate) fn party_of(why: &CloseFailure) -> Option<Cause> {
    match why {
        // the process table, a signal, a process that outlived its signal,
        // a teardown of this machine's runner (as `runner down` judges its
        // own) or a ledger of this machine
        CloseFailure::ProcessUnread { .. }
        | CloseFailure::RecordingNotInterrupted { .. }
        | CloseFailure::RecordingIgnoredInterrupt { .. }
        | CloseFailure::RunnerLauncherUnread { .. }
        | CloseFailure::RunnerNotStopped { .. }
        | CloseFailure::SupervisorNotKilled { .. }
        | CloseFailure::ForwardNotSignalled { .. }
        | CloseFailure::ForwardIgnoredTerm { .. }
        | CloseFailure::NewerRow { .. }
        | CloseFailure::EmulatorProcessLeft { .. }
        | CloseFailure::SettingsStillListed { .. }
        | CloseFailure::AndroidRunnerUnread { .. }
        | CloseFailure::AndroidRunnerNotStopped { .. } => Some(Cause::Host),
        CloseFailure::Shutdown { error, .. } => {
            crate::error::party(crate::error::simctl_cause(error))
        }
        // a failure of several takes the first's party; restore says the
        // newest change first, as it put them back
        CloseFailure::SettingsNotRestored(each) => {
            each.first().and_then(|e| crate::error::party(e.cause()))
        }
        CloseFailure::ReverseNotRemoved(error) => reverse_party(error),
        CloseFailure::EmulatorNotStopped(error) => stop_party(error),
    }
}

fn reverse_party(error: &ReverseError) -> Option<Cause> {
    match error {
        ReverseError::NoAdb(_) | ReverseError::NotRun { .. } | ReverseError::TimedOut { .. } => {
            Some(Cause::Host)
        }
        ReverseError::Refused { .. } => None,
    }
}

fn stop_party(error: &StopError) -> Option<Cause> {
    match error {
        // an adb that did not come back is judged as `AdbError::TimedOut` is
        StopError::NoAdb(_)
        | StopError::KillNotRun(_)
        | StopError::KillTimedOut { .. }
        | StopError::NotAuthorized(_) => Some(Cause::Host),
        StopError::NotListed { why, .. } | StopError::NotListedAfterKill { why, .. } => {
            inventory_party(why)
        }
        StopError::KillRefused { .. } => None,
        // told to quit and still there, as `AdbError::StillListed` is judged
        StopError::StillListed { .. } => Some(Cause::Device),
    }
}

fn inventory_party(why: &InventoryError) -> Option<Cause> {
    match why {
        InventoryError::NotRun(_) | InventoryError::TimedOut { .. } => Some(Cause::Host),
        InventoryError::Exited { .. } => None,
        InventoryError::NotText(_) => Some(Cause::Smix),
        InventoryError::Unread(error) => crate::error::adb_whose(error),
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod wrapped_tests;
