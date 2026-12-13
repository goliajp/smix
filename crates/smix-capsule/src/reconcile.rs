//! Close what a dead holder left open, by the path it never got to take.
//!
//! [`smix_lease`] decides *what* is owed; this decides nothing and does
//! all of it. Every action re-verifies the process it is about to signal
//! before signalling it — the plan was written by a holder that is now
//! gone, and between then and now the kernel may have handed its pids to
//! somebody else. A cleanup that skipped that check would be the one bug
//! this whole mechanism exists to prevent, wearing the mechanism's own
//! uniform.

use crate::holder_gate::DownError;
pub use crate::reconcile_failure::CloseFailure;
use crate::runner::TargetRefusal;
use smix_lease::{CleanupAction, ProcIdentity};
use std::time::Duration;

mod supervisor;
use supervisor::stop_supervisor;

/// What became of one owed close.
#[derive(Debug)]
pub enum Outcome {
    /// Closed gracefully.
    Closed(String),
    /// The process was already gone — nothing to close, and that is a
    /// success: the ledger outliving its resource is the ordinary case
    /// after a hard kill.
    AlreadyGone(String),
    /// The pid is alive but is no longer what the ledger recorded.
    /// Deliberately not signalled.
    Skipped(String),
    /// The close was attempted and failed. Reported, never swallowed:
    /// the next holder needs to know the device is not clean.
    Failed(CloseFailure),
    /// The close was not attempted: somebody else's run is on the device,
    /// or whose it is could not be read. Nothing after it in the plan runs.
    Refused(String),
}

impl Outcome {
    /// One line, for the report a person reads.
    pub fn line(&self) -> String {
        match self {
            Outcome::Closed(s)
            | Outcome::AlreadyGone(s)
            | Outcome::Skipped(s)
            | Outcome::Refused(s) => s.clone(),
            Outcome::Failed(why) => why.to_string(),
        }
    }

    /// Did this leave the device in a state the next holder can trust?
    pub fn is_clean(&self) -> bool {
        match self {
            Outcome::Closed(_) | Outcome::AlreadyGone(_) | Outcome::Skipped(_) => true,
            Outcome::Failed(_) | Outcome::Refused(_) => false,
        }
    }
}

/// Is this pid still the process the ledger recorded?
fn still_the_same(recorded: &ProcIdentity) -> Result<bool, Outcome> {
    // unreadable is a failure, not a skip: a skip counts as clean
    let probe = smix_lease::holder::probe_checked(recorded).map_err(|e| {
        Outcome::Failed(CloseFailure::ProcessUnread {
            pid: recorded.pid,
            error: e,
        })
    })?;
    if !probe.pid_exists {
        return Err(Outcome::AlreadyGone(format!(
            "pid {} already exited",
            recorded.pid
        )));
    }
    if !probe.identity_matches {
        return Err(Outcome::Skipped(format!(
            "pid {} is alive but is no longer the recorded process — not signalled",
            recorded.pid
        )));
    }
    Ok(true)
}

/// Whether `pid` is gone within `limit`, asked every `step`. Timed rather
/// than counted: a count of asks left the wait as long as the asks took,
/// and on a loaded machine one `ps` takes far longer than the step.
fn exited_within(pid: u32, limit: Duration, step: Duration) -> bool {
    let deadline = smix_adb::wait::Deadline::after(limit);
    loop {
        let look = deadline.look();
        // a pid that cannot be read has not been seen to exit
        if smix_lease::holder::identify_checked(pid).is_ok_and(|p| p.is_none()) {
            return true;
        }
        if deadline.passed_by(look) {
            return false;
        }
        std::thread::sleep(step);
    }
}

/// SIGINT and wait, so a `simctl` recording flushes its mp4 trailer.
///
/// The wait is the point: SIGINT then walking away leaves the encoder
/// mid-flush, which is the truncated file the hard kill would have
/// produced anyway.
fn stop_recording(path: &str, proc: &ProcIdentity) -> Outcome {
    if let Err(o) = still_the_same(proc) {
        return o;
    }
    // This crate denies unsafe; signalling goes through the same
    // `kill` shell-out `runner.rs` uses, so there is one spelling of
    // "send a signal" in here rather than two.
    let sent = crate::runner::signal(proc.pid, "-INT");
    if exited_within(
        proc.pid,
        Duration::from_secs(10),
        Duration::from_millis(100),
    ) {
        return Outcome::Closed(format!("recording stopped, {path} kept its trailer"));
    }
    if let Err(e) = sent {
        return Outcome::Failed(CloseFailure::RecordingNotInterrupted {
            pid: proc.pid,
            path: path.to_string(),
            error: e,
        });
    }
    Outcome::Failed(CloseFailure::RecordingIgnoredInterrupt {
        pid: proc.pid,
        path: path.to_string(),
    })
}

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
fn stop_runner(
    port: u16,
    proc: &ProcIdentity,
    target_refusal: Option<&TargetRefusal<'_>>,
) -> Outcome {
    let probe = match smix_lease::holder::probe_checked(proc) {
        Ok(p) => p,
        Err(e) => {
            return Outcome::Failed(CloseFailure::RunnerLauncherUnread { port, error: e });
        }
    };
    let how = if !probe.pid_exists {
        "launcher already exited; cleared the port and the session it left"
    } else if !probe.identity_matches {
        "launcher's pid was reused — not signalled; cleared the port instead"
    } else {
        "stopped SIGINT-first"
    };
    // No: reconcile acts on a ledger row, so the runner it is closing
    // is recorded by definition. Anything else on the port is not the
    // session being settled.
    let held = std::cell::RefCell::new(None);
    let result = match target_refusal {
        Some(refusal) => crate::runner::down_guarded(port, &|udid| {
            let why = refusal(udid)?;
            held.replace(Some(why.clone()));
            Some(why)
        }),
        None => crate::runner::down(port),
    };
    match (held.into_inner(), result) {
        (None, Ok(())) => Outcome::Closed(format!("runner on port {port}: {how}")),
        (Some(why), Ok(())) => Outcome::Refused(format!("runner on port {port}: {why}")),
        (why, Err(DownError::Refused(error))) => {
            let why = why.map_or(error.clone(), |why| format!("{why}\n{error}"));
            Outcome::Refused(format!("runner on port {port}: {why}"))
        }
        (why, Err(DownError::Failed(error))) => {
            let error = match why {
                Some(why) => format!("{error}\n{why}"),
                None => error,
            };
            Outcome::Failed(CloseFailure::RunnerNotStopped { port, error })
        }
    }
}

/// Stop a port forwarder.
///
/// The listener lives inside a process, so ending the process ends it.
/// SIGTERM rather than SIGINT: nothing is buffering output that needs
/// flushing, and a forwarder that has already gone with its process is
/// the ordinary case, not a failure.
pub(crate) fn stop_port_forward(local_port: u16, proc: &ProcIdentity) -> Outcome {
    if let Err(o) = still_the_same(proc) {
        return o;
    }
    let sent = crate::runner::signal(proc.pid, "-TERM");
    if exited_within(proc.pid, Duration::from_secs(5), Duration::from_millis(250)) {
        return Outcome::Closed(format!("port forward on {local_port} stopped"));
    }
    if let Err(e) = sent {
        return Outcome::Failed(CloseFailure::ForwardNotSignalled {
            local_port,
            error: e,
        });
    }
    Outcome::Failed(CloseFailure::ForwardIgnoredTerm {
        local_port,
        pid: proc.pid,
    })
}

fn shutdown_sim(udid: &str, refusal: Option<&TargetRefusal<'_>>) -> Outcome {
    if smix_simctl::registry::is_emulator_serial(udid) {
        return crate::reconcile_android::shutdown_emulator(udid, || {
            refusal.and_then(|check| check(udid))
        });
    }
    if let Some(why) = refusal.and_then(|check| check(udid)) {
        return Outcome::Refused(why);
    }
    use smix_simctl::blocking::ShutdownOutcome;
    match smix_simctl::blocking::shutdown(udid) {
        Ok(ShutdownOutcome::Closed) => Outcome::Closed(format!("simulator {udid} shut down")),
        Ok(ShutdownOutcome::AlreadyOff) => {
            Outcome::AlreadyGone(format!("simulator {udid} was already shut down"))
        }
        Err(error) => Outcome::Failed(CloseFailure::Shutdown {
            udid: udid.to_string(),
            error,
        }),
    }
}

/// Perform the owed closes, in the order given.
///
/// Order is not an optimisation: the recording is stopped before the
/// runner that was driving what it recorded, and the device is shut down
/// only once nothing is left talking to it.
pub fn execute(actions: &[CleanupAction]) -> Vec<Outcome> {
    execute_with(actions, close)
}

/// [`execute`], with the close of each action handed in. A refusal ends
/// the plan: what comes after it (the shutdown above all) would end the
/// run the refusal protected. A failed close does not, since the closes
/// after it are independent of it.
pub fn execute_with(
    actions: &[CleanupAction],
    mut close: impl FnMut(&CleanupAction) -> Outcome,
) -> Vec<Outcome> {
    let mut out = Vec::with_capacity(actions.len());
    for action in actions {
        let outcome = close(action);
        let refused = match &outcome {
            Outcome::Refused(_) => true,
            Outcome::Closed(_)
            | Outcome::AlreadyGone(_)
            | Outcome::Skipped(_)
            | Outcome::Failed(_) => false,
        };
        out.push(outcome);
        if refused {
            break;
        }
    }
    out
}

fn close(action: &CleanupAction) -> Outcome {
    close_action(action, None, None)
}

/// Execute one cleanup action with the ledger's device available to actions
/// that carry only a process identity. Checks that resolve their own device
/// ask about the device they actually act on.
#[doc(hidden)]
pub fn execute_guarded_action_for(
    action: &CleanupAction,
    ledger_id: &str,
    refusal: &dyn Fn(&str) -> Option<String>,
) -> Outcome {
    close_action(action, Some(ledger_id), Some(refusal))
}

fn close_action(
    action: &CleanupAction,
    ledger_id: Option<&str>,
    target_refusal: Option<&TargetRefusal<'_>>,
) -> Outcome {
    match action {
        CleanupAction::StopRecording { path, proc } => stop_recording(path, proc),
        CleanupAction::StopRunner { port, proc } => stop_runner(*port, proc, target_refusal),
        CleanupAction::StopSupervisor { proc } => {
            stop_supervisor(proc, || target_refusal?(ledger_id?))
        }
        CleanupAction::StopPortForward { local_port, proc } => stop_port_forward(*local_port, proc),
        CleanupAction::StopAndroidRunner { port, serial, proc } => {
            if let Some(why) = target_refusal.and_then(|check| check(serial)) {
                Outcome::Refused(why)
            } else {
                crate::reconcile_android::stop_android_runner(*port, serial, proc, || {
                    target_refusal.and_then(|check| check(serial))
                })
            }
        }
        // Failed, not Skipped: `is_ok` is what a caller reads to
        // decide the teardown finished, and a device still holding
        // something nothing here can close has not finished. The
        // sentence names the kind so the answer — run the smix that
        // wrote it — is in the message rather than in someone's head.
        CleanupAction::CannotClose { kind } => {
            Outcome::Failed(CloseFailure::NewerRow { kind: kind.clone() })
        }
        CleanupAction::RemoveReversePort {
            serial,
            device_port,
        } => {
            if let Some(why) = target_refusal.and_then(|check| check(serial)) {
                Outcome::Refused(why)
            } else {
                crate::reconcile_android::remove_reverse_port(serial, *device_port, || {
                    target_refusal.and_then(|check| check(serial))
                })
            }
        }
        CleanupAction::RestoreEnvironment { device_id, changes } => {
            let failed =
                smix_target::environment::restore(device_id, changes, &smix_adb::std_command);
            if !failed.is_empty() {
                return Outcome::Failed(CloseFailure::SettingsNotRestored(failed));
            }
            match crate::runner::machine_leases().and_then(|leases| {
                smix_lease::environment::forget(&leases, device_id).map_err(|e| e.to_string())
            }) {
                Ok(()) => Outcome::Closed(format!(
                    "{device_id}: {} setting(s) put back",
                    changes.len()
                )),
                Err(e) => Outcome::Failed(CloseFailure::SettingsStillListed {
                    device_id: device_id.clone(),
                    error: e,
                }),
            }
        }
        CleanupAction::ShutdownSim { udid } => shutdown_sim(udid, target_refusal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ghost() -> ProcIdentity {
        ProcIdentity {
            pid: 0,
            started_at: "Thu Aug  6 10:00:00 2026".into(),
            cmd: "long gone".into(),
        }
    }

    fn impostor() -> ProcIdentity {
        ProcIdentity {
            pid: std::process::id(),
            started_at: "Thu Jan  1 00:00:00 1970".into(),
            cmd: "not us".into(),
        }
    }

    #[test]
    fn an_exited_process_is_already_gone_not_a_failure() {
        let outcomes = execute(&[CleanupAction::StopRecording {
            path: "x.mov".into(),
            proc: ghost(),
        }]);
        assert!(matches!(outcomes[0], Outcome::AlreadyGone(_)));
        assert!(outcomes[0].is_clean());
    }

    #[test]
    fn a_recycled_pid_is_never_signalled() {
        // If this ever regresses to sending a signal, it signals the test
        // process itself — which is exactly the blast radius in the field.
        // Port 1 has no runner, so `down` finds nothing to act on.
        let outcomes = execute(&[CleanupAction::StopRunner {
            port: 1,
            proc: impostor(),
        }]);
        match &outcomes[0] {
            Outcome::Closed(msg) => assert!(msg.contains("pid was reused")),
            other => panic!("expected Closed with a reused-pid note, got {other:?}"),
        }
    }

    #[test]
    fn a_dead_launcher_still_gets_the_port_cleared() {
        // The regression this pins: returning early on "already gone"
        // would report a clean device while the XCUITest session the
        // hard kill left behind still holds its automation slot.
        let outcomes = execute(&[CleanupAction::StopRunner {
            port: 1,
            proc: ghost(),
        }]);
        match &outcomes[0] {
            Outcome::Closed(msg) => assert!(msg.contains("cleared the port")),
            other => panic!("expected Closed, got {other:?}"),
        }
    }

    fn plan() -> Vec<CleanupAction> {
        vec![
            CleanupAction::StopRecording {
                path: "a.mov".into(),
                proc: ghost(),
            },
            CleanupAction::StopRunner {
                port: 1,
                proc: ghost(),
            },
            CleanupAction::ShutdownSim {
                udid: "0F0F0F0F-1111-2222-3333-444444444444".into(),
            },
        ]
    }

    #[test]
    fn a_refused_close_stops_the_plan_before_the_shutdown() {
        let mut asked = Vec::new();
        let outcomes = execute_with(&plan(), |a| {
            asked.push(std::mem::discriminant(a));
            match a {
                CleanupAction::StopRunner { .. } => Outcome::Refused("held by pid 4242".into()),
                _ => Outcome::Closed("closed".into()),
            }
        });
        assert_eq!(
            outcomes.len(),
            2,
            "expected the plan to stop at the refusal, got {outcomes:?}"
        );
        assert!(
            !asked.contains(&std::mem::discriminant(&plan()[2])),
            "the shutdown was asked for after a refusal"
        );
        assert!(!outcomes[1].is_clean(), "a refusal is not a clean close");
        let report = Reconciler.report(outcomes);
        assert!(report.iter().any(|r| !r.clean), "{report:?}");
    }

    #[test]
    fn a_failed_close_does_not_stop_the_closes_after_it() {
        let outcomes = execute_with(&plan(), |a| match a {
            CleanupAction::StopRecording { .. } => Outcome::Failed(CloseFailure::NewerRow {
                kind: "a later kind".into(),
            }),
            _ => Outcome::Closed("closed".into()),
        });
        assert_eq!(outcomes.len(), 3, "{outcomes:?}");
        assert!(!outcomes[0].is_clean());
        assert!(outcomes[2].is_clean());
    }

    #[test]
    fn outcomes_come_back_in_the_order_given() {
        let outcomes = execute(&[
            CleanupAction::StopRecording {
                path: "first.mov".into(),
                proc: ghost(),
            },
            CleanupAction::StopRunner {
                port: 1,
                proc: impostor(),
            },
        ]);
        assert!(outcomes[0].line().contains("already exited"));
        assert!(outcomes[1].line().contains("pid was reused"));
    }
}

/// The [`smix_lease::CleanupExecutor`] this crate provides.
///
/// Exists so a caller that must gate device access — the SDK — can be
/// handed the ability to settle an abandoned session without taking on a
/// dependency on runner lifecycles it has no other use for.
#[derive(Debug, Clone, Copy, Default)]
pub struct Reconciler;

impl Reconciler {
    fn report(self, outcomes: Vec<Outcome>) -> Vec<smix_lease::CleanupReport> {
        outcomes
            .into_iter()
            .map(|o| smix_lease::CleanupReport {
                line: o.line().to_string(),
                clean: o.is_clean(),
            })
            .collect()
    }
}

impl smix_lease::CleanupExecutor for Reconciler {
    fn execute(&self, actions: &[CleanupAction]) -> Vec<smix_lease::CleanupReport> {
        self.report(execute(actions))
    }
}
