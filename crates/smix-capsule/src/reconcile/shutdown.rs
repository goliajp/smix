use super::*;
use crate::shutdown_gate::{HolderVerdict, unrecorded_holder_gate};
use smix_simctl::blocking::ShutdownOutcome;

pub(super) fn shutdown_sim(
    udid: &str,
    refusal: Option<&TargetRefusal<'_>>,
    stopped: &StoppedByMe,
) -> Outcome {
    if smix_simctl::registry::is_emulator_serial(udid) {
        return crate::reconcile_android::shutdown_emulator(udid, || {
            refusal.and_then(|check| check(udid))
        });
    }
    shutdown_simulator(
        udid,
        refusal,
        |device| unrecorded_holder_gate(device, stopped),
        smix_simctl::blocking::shutdown,
    )
}

/// Shut an iOS simulator down once the caller and then the runner sessions
/// on this machine let it.
fn shutdown_simulator(
    udid: &str,
    refusal: Option<&TargetRefusal<'_>>,
    gate: impl FnOnce(&str) -> HolderVerdict,
    shutdown: impl FnOnce(&str) -> Result<ShutdownOutcome, smix_simctl::DeviceControlError>,
) -> Outcome {
    if let Some(why) = refusal.and_then(|check| check(udid)) {
        return Outcome::Refused(why);
    }
    if let HolderVerdict::Refuse { why } = gate(udid) {
        return Outcome::Refused(why);
    }
    match shutdown(udid) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner_view::{Listener, Session, Survey};
    use crate::shutdown_gate::holder_verdict;

    const SIM: &str = "0F0F0F0F-1111-2222-3333-444444444444";

    fn held() -> HolderVerdict {
        HolderVerdict::Refuse {
            why: "the runner on port 22096 is driven by `xcodebuild` session pid 4100".into(),
        }
    }

    // red when the reconcile's shutdown of a simulator does not ask the
    // runner sessions on this machine first
    #[test]
    fn a_reconcile_does_not_shut_down_a_simulator_a_session_drives() {
        let outcome = shutdown_simulator(
            SIM,
            None,
            |_| held(),
            |udid| panic!("{udid} was shut down under a session"),
        );
        let Outcome::Refused(why) = outcome else {
            panic!("not a refusal: {outcome:?}");
        };
        assert!(why.contains("session pid 4100"), "{why}");
    }

    #[test]
    fn a_runner_the_plan_stopped_does_not_hold_the_shutdown_after_it() {
        let (outcomes, shut_down) = settle_runner(Ok(true));
        assert_eq!(shut_down, 1, "{outcomes:?}");
        assert!(
            matches!(
                outcomes.as_slice(),
                [Outcome::Closed(_), Outcome::Closed(_)]
            ),
            "{outcomes:?}"
        );
    }

    #[test]
    fn a_runner_the_plan_failed_to_stop_still_holds_the_shutdown_after_it() {
        let (outcomes, shut_down) = settle_runner(Err(()));
        assert_eq!(shut_down, 0, "{outcomes:?}");
        assert!(
            matches!(outcomes.as_slice(), [Outcome::Failed(_), Outcome::Refused(why)] if why.contains("session pid 4100")),
            "{outcomes:?}"
        );
    }

    #[test]
    fn a_closed_port_without_a_signal_does_not_exempt_a_session() {
        let (outcomes, shut_down) = settle_runner(Ok(false));
        assert_eq!(shut_down, 0, "{outcomes:?}");
        assert!(
            matches!(outcomes.as_slice(), [Outcome::Closed(_), Outcome::Refused(why)] if why.contains("session pid 4100")),
            "{outcomes:?}"
        );
    }

    fn settle_runner(stops: Result<bool, ()>) -> (Vec<Outcome>, usize) {
        let plan = [
            CleanupAction::StopRunner {
                port: 22095,
                proc: ProcIdentity {
                    pid: 4100,
                    started_at: "Tue Dec 15 09:00:00 2026".into(),
                    cmd: "xcodebuild test".into(),
                },
            },
            CleanupAction::ShutdownSim { udid: SIM.into() },
        ];
        let exiting = || Survey {
            listeners: vec![Listener {
                port: 22095,
                device_id: SIM.into(),
                app_pid: 9095,
                session: Session::Pid(4100),
            }],
            not_asked: Vec::new(),
        };
        let shut = std::cell::Cell::new(0);
        let outcomes = execute_with_runner_stops(
            &plan,
            &mut StoppedByMe::default(),
            |action, stopped| match (action, stops) {
                (CleanupAction::StopRunner { port, proc }, Ok(signalled)) => {
                    if signalled {
                        stopped.record(*port, proc.pid, 10);
                    }
                    Outcome::Closed("runner port closed".into())
                }
                (CleanupAction::StopRunner { port, .. }, Err(())) => {
                    Outcome::Failed(CloseFailure::RunnerNotStopped {
                        port: *port,
                        error: "the port still answers".into(),
                    })
                }
                (CleanupAction::ShutdownSim { udid }, _) => shutdown_simulator(
                    udid,
                    None,
                    |device| holder_verdict(device, stopped, exiting(), |_| Some(10)),
                    |_| {
                        shut.set(shut.get() + 1);
                        Ok(ShutdownOutcome::Closed)
                    },
                ),
                other => panic!("unexpected close: {other:?}"),
            },
        );
        (outcomes, shut.get())
    }
}
