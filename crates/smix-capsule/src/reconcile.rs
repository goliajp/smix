//! Close what a dead holder left open, by the path it never got to take.
//!
//! [`smix_lease`] decides *what* is owed; this decides nothing and does
//! all of it. Every action re-verifies the process it is about to signal
//! before signalling it — the plan was written by a holder that is now
//! gone, and between then and now the kernel may have handed its pids to
//! somebody else. A cleanup that skipped that check would be the one bug
//! this whole mechanism exists to prevent, wearing the mechanism's own
//! uniform.

pub use crate::reconcile_failure::CloseFailure;
use crate::runner::TargetRefusal;
use smix_lease::{CleanupAction, ProcIdentity};

mod process;
mod runner_close;
mod shutdown;
mod supervisor;
use crate::shutdown_gate::StoppedByMe;
pub(crate) use process::stop_port_forward;
use process::stop_recording;
use runner_close::stop_runner;
use shutdown::shutdown_sim;
use supervisor::stop_supervisor;

/// What became of one owed close.
#[derive(Debug)]
pub enum Outcome {
    /// Closed gracefully.
    Closed(String),
    /// The process was already gone — nothing to close, and that is a
    /// success: the ledger outliving its resource is the ordinary case
    /// after a hard kill. So is a setting of an AVD that has quit when
    /// another has its port.
    AlreadyGone(String),
    /// The pid is alive but is no longer what the ledger recorded.
    /// Deliberately not signalled.
    Skipped(String),
    /// The close was attempted and failed. Reported, never swallowed:
    /// the next holder needs to know the device is not clean.
    Failed(CloseFailure),
    /// Somebody else's run or emulator is on the device, or whose it is could
    /// not be read. The sentence says what was done before that was seen, if
    /// anything was. Nothing after it in the plan runs.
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

/// Perform the closes `ledger_id`'s ledger owes, in the order given. A
/// runner is closed by that ledger's own row, never by its port.
///
/// Order is not an optimisation: the recording is stopped before the
/// runner that was driving what it recorded, and the device is shut down
/// only once nothing is left talking to it.
pub fn execute(ledger_id: &str, actions: &[CleanupAction]) -> Vec<Outcome> {
    execute_with_runner_stops(actions, &mut StoppedByMe::default(), |action, stopped| {
        close_action(action, ledger_id, None, stopped)
    })
}

/// [`execute`], with the close of each action handed in. A refusal ends
/// the plan: what comes after it (the shutdown above all) would end the
/// run the refusal protected. A failed close does not, since the closes
/// after it are independent of it.
pub fn execute_with(
    actions: &[CleanupAction],
    mut close: impl FnMut(&CleanupAction) -> Outcome,
) -> Vec<Outcome> {
    execute_with_runner_stops(actions, &mut StoppedByMe::default(), |action, _| {
        close(action)
    })
}

/// [`execute_with`], with each close also given the runners the plan has
/// stopped so far, so the shutdown can distinguish a session still exiting.
/// Keep the same `stopped` across all parts of one plan.
pub fn execute_with_runner_stops(
    actions: &[CleanupAction],
    stopped: &mut StoppedByMe,
    mut close: impl FnMut(&CleanupAction, &mut StoppedByMe) -> Outcome,
) -> Vec<Outcome> {
    let mut out = Vec::with_capacity(actions.len());
    for action in actions {
        let outcome = close(action, stopped);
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

/// Execute one cleanup action with the ledger's device available to actions
/// that carry only a process identity. Checks that resolve their own device
/// ask about the device they actually act on.
#[doc(hidden)]
pub fn execute_guarded_action_for(
    action: &CleanupAction,
    ledger_id: &str,
    refusal: &dyn Fn(&str) -> Option<String>,
) -> Outcome {
    execute_guarded_action_with_runner_stops(
        action,
        ledger_id,
        refusal,
        &mut StoppedByMe::default(),
    )
}

/// [`execute_guarded_action_for`], with the runner stops from the same plan.
pub fn execute_guarded_action_with_runner_stops(
    action: &CleanupAction,
    ledger_id: &str,
    refusal: &dyn Fn(&str) -> Option<String>,
    stopped: &mut StoppedByMe,
) -> Outcome {
    close_action(action, ledger_id, Some(refusal), stopped)
}

fn close_action(
    action: &CleanupAction,
    ledger_id: &str,
    target_refusal: Option<&TargetRefusal<'_>>,
    stopped: &mut StoppedByMe,
) -> Outcome {
    match action {
        CleanupAction::StopRecording { path, proc } => stop_recording(path, proc),
        CleanupAction::StopRunner { port, proc } => {
            stop_runner(*port, proc, ledger_id, target_refusal, stopped)
        }
        CleanupAction::StopSupervisor { proc } => {
            stop_supervisor(proc, || target_refusal?(ledger_id))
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
            use smix_target::environment::{another_avd, not_put_on};
            let leases = crate::runner::machine_leases();
            let another = match leases.and_then(|leases| another_avd(device_id, &leases)) {
                Ok(another) => another,
                Err(why) => {
                    return Outcome::Refused(format!(
                        "{device_id}: whose settings a run changed was not read, so none was put \
                         back: {why}"
                    ));
                }
            };
            if let Some((quit, there)) = another {
                let said = format!("{device_id}: {}", not_put_on(&quit, &there, changes));
                return match forget_the_settings(device_id) {
                    Ok(()) => Outcome::AlreadyGone(said),
                    Err(error) => Outcome::Failed(CloseFailure::SettingsStillListed {
                        device_id: device_id.clone(),
                        error: format!("{said}; {error}"),
                    }),
                };
            }
            let failed =
                smix_target::environment::restore(device_id, changes, &smix_adb::std_command);
            if !failed.is_empty() {
                return Outcome::Failed(CloseFailure::SettingsNotRestored(failed));
            }
            match forget_the_settings(device_id) {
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
        CleanupAction::ShutdownSim { udid } => shutdown_sim(udid, target_refusal, stopped),
    }
}

fn forget_the_settings(device_id: &str) -> Result<(), String> {
    let leases = crate::runner::machine_leases()?;
    smix_lease::environment::forget(&leases, device_id).map_err(|e| e.to_string())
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

    #[test]
    fn an_exited_process_is_already_gone_not_a_failure() {
        let outcomes = execute(
            "NO-LEDGER",
            &[CleanupAction::StopRecording {
                path: "x.mov".into(),
                proc: ghost(),
            }],
        );
        assert!(matches!(outcomes[0], Outcome::AlreadyGone(_)));
        assert!(outcomes[0].is_clean());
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

    // red when the runner's refusal after a stop it made turns into a failure,
    // which the plan goes on past to the shutdown
    #[test]
    fn a_refusal_after_a_partial_stop_stops_the_plan_before_the_shutdown() {
        use crate::runner::{Unrecorded, end_unrecorded};
        let mut asked = Vec::new();
        let outcomes = execute_with(&plan(), |a| {
            asked.push(std::mem::discriminant(a));
            let CleanupAction::StopRunner { port, .. } = a else {
                return Outcome::Closed("closed".into());
            };
            // the recorded runner was stopped; a colleague's session is left
            let mut problems = vec!["port 1 still answers /health after teardown".into()];
            let decided = Unrecorded::Reported(vec![4100]);
            let said = end_unrecorded(
                *port,
                Some("RECONCILE-DEVICE"),
                decided,
                true,
                &mut problems,
                &mut |pid, _| panic!("signalled {pid}"),
            );
            runner_close::runner_outcome(*port, "stopped SIGINT-first", None, said.map(|_| ()))
        });
        assert_eq!(
            outcomes.len(),
            2,
            "the plan went past the refusal: {outcomes:?}"
        );
        assert!(!asked.contains(&std::mem::discriminant(&plan()[2])));
        let Outcome::Refused(why) = &outcomes[1] else {
            panic!("not a refusal: {outcomes:?}");
        };
        assert!(
            why.contains("still answers") && why.contains("pid 4100"),
            "{why}"
        );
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
        let recording = |proc| CleanupAction::StopRecording {
            path: "x.mov".into(),
            proc,
        };
        let reused = ProcIdentity {
            pid: std::process::id(),
            ..ghost()
        };
        let outcomes = execute("NO-LEDGER", &[recording(ghost()), recording(reused)]);
        assert_eq!(outcomes.len(), 2);
        assert!(matches!(outcomes[0], Outcome::AlreadyGone(_)));
        assert!(matches!(outcomes[1], Outcome::Skipped(_)));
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
    fn execute(
        &self,
        device_id: &str,
        actions: &[CleanupAction],
    ) -> Vec<smix_lease::CleanupReport> {
        self.report(execute(device_id, actions))
    }
}
