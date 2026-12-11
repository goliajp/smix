//! What a cleanup could not close or put back: how many, and whose the
//! first one was. A failure built from several takes the cause of the
//! first that failed.

use smix_adb::forwarding::ReverseError;
use smix_adb::shutdown::{InventoryError, StopError};
use smix_capsule::reconcile::CloseFailure;
use smix_error::Cause;
use smix_target::environment::{PutFailure, ReadFailure, StepFailure, Unparsed};

/// How many failed, and the party of the first (`None` inside when it
/// names none); nothing failed while `first` is `None`.
#[derive(Debug, Default)]
pub(crate) struct Failures {
    count: usize,
    first: Option<Option<Cause>>,
}

impl Failures {
    /// One more that failed, for `party`.
    pub(crate) fn add(&mut self, party: Option<Cause>) {
        self.count += 1;
        self.first.get_or_insert(party);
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
        Failures {
            count: self.count + later.count,
            first: self.first.or(later.first),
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
        | CloseFailure::SettingsStillListed { .. }
        | CloseFailure::AndroidRunnerUnread { .. }
        | CloseFailure::AndroidRunnerNotStopped { .. } => Some(Cause::Host),
        CloseFailure::Shutdown { error, .. } => {
            crate::error::party(crate::error::simctl_cause(error))
        }
        // a failure of several takes the first's party; restore says the
        // newest change first, as it put them back
        CloseFailure::SettingsNotRestored(each) => each.first().and_then(|e| put_party(&e.why)),
        CloseFailure::ReverseNotRemoved(error) => reverse_party(error),
        CloseFailure::EmulatorNotStopped(error) => stop_party(error),
    }
}

/// Whose failure a setting not put back is; nothing where the tool
/// answered in failure and only its words say why.
fn put_party(why: &PutFailure) -> Option<Cause> {
    match why {
        // a ledger row of this machine names a setting this smix has no
        // command for on this device, as a row of a newer smix's is
        PutFailure::NoCommand(_) => Some(Cause::Host),
        PutFailure::Step(step) => step_party(step),
        // the device took the command and holds another value
        PutFailure::ReadsBack { .. } => Some(Cause::Device),
        PutFailure::NotReadBack { why, .. } => read_party(why),
    }
}

fn read_party(why: &ReadFailure) -> Option<Cause> {
    match why {
        ReadFailure::NoCommand(_) => Some(Cause::Host),
        ReadFailure::Step(step) => step_party(step),
        // the tool answered and smix could not read the answer
        ReadFailure::Unparsed(Unparsed::Answer { .. }) => Some(Cause::Smix),
        // the emulator's network is set to what smix does not set
        ReadFailure::Unparsed(Unparsed::NetworkSetElsewhere) => Some(Cause::Device),
    }
}

fn step_party(step: &StepFailure) -> Option<Cause> {
    match step {
        // the tool of this machine could not be had or started
        StepFailure::NoAdb(_) | StepFailure::NotStarted { .. } => Some(Cause::Host),
        StepFailure::Answered { .. } => None,
    }
}

fn reverse_party(error: &ReverseError) -> Option<Cause> {
    match error {
        ReverseError::NoAdb(_) | ReverseError::NotRun { .. } => Some(Cause::Host),
        ReverseError::Refused { .. } => None,
    }
}

fn stop_party(error: &StopError) -> Option<Cause> {
    match error {
        StopError::NoAdb(_) | StopError::KillNotRun(_) => Some(Cause::Host),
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
        InventoryError::NotRun(_) => Some(Cause::Host),
        InventoryError::Exited { .. } => None,
        InventoryError::NotText(_) => Some(Cause::Smix),
        InventoryError::Unread(error) => crate::error::adb_whose(error),
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod wrapped_tests;
