//! Whose failure it is when an iOS runner was not brought up, cycled or
//! supervised: read from the step that stopped it, never from the sentence.

use crate::CliError;
use smix_capsule::bring_up::BringUpError;
use smix_capsule::device_fence::Refused;
use smix_capsule::holder_gate::DownError;
use smix_capsule::runner::{
    AttemptError, CycleError, CycleTrigger, ProjectMissing, ServedBy, SessionProbe, StillWaiting,
    SuperviseError, UpError,
};
use smix_error::Cause;

/// A bring-up through the admission of a simulator; `prepared` is the
/// failure of the caller's own preparation, kept when it had one.
pub(crate) fn not_brought_up(e: BringUpError, prepared: Option<CliError>) -> CliError {
    let said = e.to_string();
    let cause = match e {
        // the machine has no ledger directory; another process holds the
        // simulator, or who does could not be read; no room for one more
        BringUpError::NoLedgers(_)
        | BringUpError::Held { .. }
        | BringUpError::HolderUnread(_)
        | BringUpError::NoRoom { .. } => Cause::Host,
        BringUpError::Boot(boot) => return CliError::not_booted(boot),
        BringUpError::Fenced(fence) => return fenced(fence),
        BringUpError::NotPrepared(_) => match prepared {
            Some(prepared) => return prepared,
            // the preparation said only a sentence: nothing here built one
            None => Cause::Smix,
        },
        BringUpError::Runner(up) => return not_up(up),
        // the device's registry row is not known here: judged as one
        // the caller registered
        BringUpError::Android(up) => return super::whose_android::not_up(up, true),
        // what the failure leaves is said after it; the failure decides
        BringUpError::Left { error, .. } => {
            return reworded(&not_brought_up(*error, prepared), said);
        }
    };
    CliError::said(cause, said)
}

/// A device that is not smix's to drive, judged where the fence judges it.
pub(crate) fn fenced(e: Refused) -> CliError {
    crate::fence::refused(e)
}

/// An iOS runner that did not come up.
pub(crate) fn not_up(e: UpError) -> CliError {
    let said = e.to_string();
    let cause = match e {
        // no app named, or a wait that is no number of seconds
        UpError::NoApp | UpError::NotSeconds(_) => Cause::Flow,
        // no ledger directory, the ledgers did not read, or they give the
        // port to another device
        UpError::NoLedgers(_)
        | UpError::RunnerUnread(_)
        | UpError::PortRecordedForAnother { .. } => Cause::Host,
        UpError::Fenced(fence) => return fenced(fence),
        UpError::Serving { by, .. } => return serving(by, said),
        UpError::Attempt(attempt) => return not_attempted(attempt),
        // the runner's server, built by xcodebuild on this machine, never
        // answered in the time given
        UpError::GaveUp {
            waited: StillWaiting::ForTheServer,
            ..
        } => Cause::Host,
        // the server answered and the app session on the device never bound
        UpError::GaveUp {
            waited: StillWaiting::ForTheSession { .. },
            ..
        } => Cause::Device,
        UpError::Relaunch { error, .. } => return CliError::tool_said(&error, said),
        UpError::Cycle(cycle) => return not_cycled(*cycle),
    };
    CliError::said(cause, said)
}

fn serving(by: ServedBy, said: String) -> CliError {
    let cause = match by {
        // the port is another runner's, or a process nothing recorded
        ServedBy::Another | ServedBy::Unrecorded => Cause::Host,
        // the runner said the app under its session was reinstalled or
        // terminated
        ServedBy::ThisUnusable {
            probe: SessionProbe::Gone { .. },
        } => Cause::App,
        ServedBy::ThisUnusable {
            probe: SessionProbe::Silent { .. },
        } => {
            return CliError::unjudged(
                "which of the app, the runner or the device stopped answering /tree",
                said,
            );
        }
        // a usable session is reported up and never refused
        ServedBy::ThisUnusable {
            probe: SessionProbe::Usable,
        } => Cause::Smix,
    };
    CliError::said(cause, said)
}

/// One attempt at a runner that ended without one.
pub(crate) fn not_attempted(e: AttemptError) -> CliError {
    let said = e.to_string();
    let cause = match e {
        // the path the caller named does not exist
        AttemptError::Project(ProjectMissing::Named(_)) => Cause::Flow,
        AttemptError::Refused { refused, .. } => smix_target::registration::refusal_cause(&refused),
        // this machine keeps no runner project, its runner sources do not
        // match this CLI, a file, process or ledger of it failed, or its port
        // went to another device's runner
        AttemptError::Project(ProjectMissing::Installed { .. })
        | AttemptError::RunnerDir(_)
        | AttemptError::Log { .. }
        | AttemptError::LogHandle(_)
        | AttemptError::Spawn(_)
        | AttemptError::NoCommonWire { .. }
        | AttemptError::VersionMismatch { .. }
        | AttemptError::NotReaped { .. }
        | AttemptError::Ledger(_)
        | AttemptError::PortRecordedForAnother(_)
        | AttemptError::Stop(_)
        | AttemptError::Forwarder(_) => Cause::Host,
        // a crash report of the app was written after the launch
        AttemptError::ExitedEarly { crash: Some(_), .. } => Cause::App,
        AttemptError::ExitedEarly { crash: None, .. } => {
            return CliError::unjudged(
                "a typed reason from xcodebuild for why it exited before the runner answered",
                said,
            );
        }
        // the device waited on its owner (locked, not trusted), or the
        // phone did not turn on automation mode, which its owner's
        // developer setting decides
        AttemptError::DeviceNotReady { .. } | AttemptError::AutomationModeTimedOut { .. } => {
            Cause::Device
        }
        // the attempt's own failure decides, the forwarder's is said after
        AttemptError::ForwarderAfter { attempt, .. } => {
            return reworded(&not_attempted(*attempt), said);
        }
        // what the attempt leaves is said after it; the failure decides
        AttemptError::Left { error, .. } => return reworded(&not_attempted(*error), said),
    };
    CliError::said(cause, said)
}

/// Whose failure a refused teardown on `device` is: the registry's answer
/// where the device may not be reached any more, else this machine's, where
/// another run holds it or whose it is did not read.
pub(crate) fn refused_whose(device: Option<&str>) -> Cause {
    device
        .and_then(|device| smix_lease::reach::allowed(device).err())
        .map_or(Cause::Host, |refused| {
            smix_target::registration::refusal_cause(&refused)
        })
}

/// A cycle that did not bring its runner back.
pub(crate) fn not_cycled(e: CycleError) -> CliError {
    let said = e.to_string();
    let cause = match e {
        // the caller named a port or a device no runner is recorded for
        CycleError::NotRecorded(_) | CycleError::DeviceNotRecorded(_) => Cause::Flow,
        // no ledger directory, the ledgers or the build's record did not
        // read, the teardown was refused by another holder, or a step of it
        // on this machine (a signal, the process table, a forward, a ledger
        // row, the port) failed, as `runner down` judges the same error; or
        // another device is recorded on the runner's port
        CycleError::NoLedgers(_)
        | CycleError::PortShared { .. }
        | CycleError::RunnerUnread(_)
        | CycleError::Rebuild(_)
        | CycleError::Down(DownError::Failed(_)) => Cause::Host,
        CycleError::Down(DownError::Refused { ref device, .. }) => refused_whose(device.as_deref()),
        CycleError::Refused { refused, .. } => smix_target::registration::refusal_cause(&refused),
        CycleError::Up(up) => return not_up(up),
        CycleError::AndroidDown(down) => return super::whose::android_not_down(down),
        // its row names the device, so the caller named one that is known
        CycleError::AndroidUp(up) => return super::whose_android::not_up(*up, true),
        // what the cycle leaves is said after it; the failure decides
        CycleError::Left { error, .. } => return reworded(&not_cycled(*error), said),
    };
    CliError::said(cause, said)
}

/// The runner's apps are still on the simulator.
pub(crate) fn not_uninstalled(e: smix_capsule::runner::UninstallError) -> CliError {
    use smix_capsule::runner::UninstallError as E;
    let said = e.to_string();
    match e {
        // the ledgers did not read, another run holds the simulator, or a
        // step of the teardown on this machine failed
        E::Ledgers(_) | E::NotStopped(_) => CliError::host(said),
        E::NotRead { error, .. } | E::NotRemoved { error, .. } => CliError::tool_said(&error, said),
    }
}

/// A supervisor that stopped.
pub(crate) fn not_supervised(e: SuperviseError) -> CliError {
    let said = e.to_string();
    let cause = match e {
        SuperviseError::NotRecorded(_) | SuperviseError::DeviceNotRecorded(_) => Cause::Flow,
        SuperviseError::Unregistered { ref why, .. } => why.cause(),
        SuperviseError::NoLedgers(_)
        // the ledger records the runner on another port, or another one
        | SuperviseError::MovedPort { .. }
        | SuperviseError::Replaced { .. }
        | SuperviseError::RunnerUnread(_)
        | SuperviseError::NoLog(_) => Cause::Host,
        // every cycle the supervisor makes is asked for by something it
        // reads on this machine: its own probe of the runner's port, or
        // xcodebuild's log
        SuperviseError::Storm {
            trigger: CycleTrigger::Health | CycleTrigger::XcodebuildLog { .. },
            ..
        } => Cause::Host,
        SuperviseError::Cycle(cycle) => return reworded(&not_cycled(cycle), said),
    };
    CliError::said(cause, said)
}

/// `said`, a sentence built around a failure judged as `inner`.
pub(crate) fn reworded(inner: &CliError, said: String) -> CliError {
    CliError::unjudged_unless(
        "a typed reason for the failure the sentence is built around, which gave words only",
        crate::error::party(inner.whose()),
        said,
    )
    .with_misses_of(inner)
}

#[cfg(test)]
mod tests;
