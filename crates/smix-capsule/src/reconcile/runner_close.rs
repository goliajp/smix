use super::*;
use crate::holder_gate::DownError;
use crate::runner::{Named, Stopped};

/// Hand the runner to the teardown that already knows how to end an
/// XCUITest session without a crash dialog.
///
/// This deliberately calls the existing path rather than sending signals
/// here. A second implementation of "stop the runner" would be a second
/// place for the SIGINT-first discipline to be forgotten.
///
/// The teardown runs **whatever the probe found**, and that is the point.
/// A hard-killed `xcodebuild` leaves things its own death did not take
/// with it: the XCUITest session on the device, and whoever still answers
/// on the port. Returning early on "the launcher is already gone" would
/// declare the device clean while a session still occupies its automation
/// slot — the failure this whole mechanism exists to prevent.
///
/// Skipping is therefore about signals, not about the teardown: `down`
/// checks the recorded pid is still an `xcodebuild` before signalling it,
/// so a recycled pid is safe to hand it. The probe here only decides how
/// to describe what happened.
///
/// With the ledger the action came from, that ledger's own rows are closed;
/// the port may be another device's by now, and is not cleared then.
pub(super) fn stop_runner(
    port: u16,
    proc: &ProcIdentity,
    ledger_id: Option<&str>,
    target_refusal: Option<&TargetRefusal<'_>>,
    stopped: &mut StoppedByMe,
) -> Outcome {
    let probe = match smix_lease::holder::probe_checked(proc) {
        Ok(p) => p,
        Err(e) => {
            return Outcome::Failed(CloseFailure::RunnerLauncherUnread { port, error: e });
        }
    };
    let held = std::cell::RefCell::new(None);
    let guarded = |udid: &str| {
        let why = target_refusal?(udid)?;
        held.replace(Some(why.clone()));
        Some(why)
    };
    let result = crate::runner::down_recorded_with_stop(
        ledger_id.map_or(Named::Port(port), Named::Device),
        target_refusal.map(|_| &guarded as &TargetRefusal<'_>),
    );
    if let Ok(Stopped {
        runner: Some((pid, started)),
        ..
    }) = &result
    {
        stopped.record(port, *pid, *started);
    }
    let how = match &result {
        Ok(Stopped {
            runner,
            beside: Some(other),
            ..
        }) => {
            let ended = match (runner, probe.pid_exists, probe.identity_matches) {
                (Some(_), _, _) => "stopped SIGINT-first",
                (None, false, _) => "launcher already exited",
                (None, true, false) => "launcher's pid was reused — not signalled",
                (None, true, true) => "no launcher was signalled",
            };
            format!(
                "{ended}; its row was dropped, and the port was not asked: {}",
                other.beside_a_close()
            )
        }
        Ok(Stopped {
            runner: Some(_), ..
        }) => "stopped SIGINT-first".into(),
        _ if !probe.pid_exists => {
            "launcher already exited; cleared the port and the session it left".into()
        }
        _ if !probe.identity_matches => {
            "launcher's pid was reused — not signalled; cleared the port instead".into()
        }
        _ => "cleared the port without signalling a launcher".to_string(),
    };
    runner_outcome(port, &how, held.into_inner(), result.map(|_| ()))
}

/// What a runner's close says, from the device the caller refused, `held`,
/// and what the teardown answered.
pub(super) fn runner_outcome(
    port: u16,
    how: &str,
    held: Option<String>,
    result: Result<(), DownError>,
) -> Outcome {
    match (held, result) {
        (None, Ok(())) => Outcome::Closed(format!("runner on port {port}: {how}")),
        (Some(why), Ok(())) => Outcome::Refused(format!("runner on port {port}: {why}")),
        (_, Err(DownError::Refused { why, .. })) => {
            Outcome::Refused(format!("runner on port {port}: {why}"))
        }
        (Some(why), Err(DownError::Failed(error))) => {
            Outcome::Refused(format!("runner on port {port}: {error}\n{why}"))
        }
        (None, Err(DownError::Failed(error))) => {
            Outcome::Failed(CloseFailure::RunnerNotStopped { port, error })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_runner_with_an_earlier_failure_refuses_reconcile() {
        let outcome = runner_outcome(
            22096,
            "not reached",
            Some("pid 4100 holds its device".into()),
            Err(DownError::Failed("the port forward still answers".into())),
        );
        let Outcome::Refused(why) = outcome else {
            panic!("reconcile would continue: {outcome:?}");
        };
        assert_eq!(
            why,
            "runner on port 22096: the port forward still answers\npid 4100 holds its device"
        );
    }
}
