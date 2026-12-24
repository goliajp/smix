//! `smix capsule down`: reverse `capsule up` without ending somebody
//! else's run or turning off a device this capsule did not turn on.
//!
//! It used to stop the runner, and when that was refused it went on to
//! stop the capture, shut the simulator down and delete its record
//! anyway. A capsule record does not say who booted the device either;
//! the boot row in the device's ledger does.

use smix_capsule::holder_gate::DownError;
use smix_capsule::shutdown_gate::{HolderVerdict, StoppedByMe, unrecorded_holder_gate};

use crate::capsule::{CapsuleStateError, CaptureError, Records, post_json};
use crate::teardown_gate::{Teardown, teardown_verdict};

/// One step of `capsule down` that did not finish.
#[derive(Debug)]
pub(crate) enum Step {
    /// The runner's teardown was attempted and did not finish; its words.
    Runner(String),
    /// The device's ledger could not be read, so it was not shut down.
    Ledger(String),
    /// Whether the boot `capsule up` made is still on was not read, so the
    /// simulator was not shut down.
    BootUnread(String),
    Capture(CaptureError),
    Shutdown(smix_simctl::DeviceControlError),
    ShutdownRefused(String),
}

impl Step {
    /// What `capsule down --json` calls this step in its `steps` list.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Step::Runner(_) => "runner",
            Step::Ledger(_) => "ledger",
            Step::Capture(_) => "capture",
            Step::BootUnread(_) | Step::Shutdown(_) | Step::ShutdownRefused(_) => "shutdown",
        }
    }
}

impl std::fmt::Display for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Step::Runner(why) => write!(f, "runner: {why}"),
            Step::Ledger(why) => write!(
                f,
                "shutdown skipped, the device's ledger could not be read: {why}"
            ),
            Step::BootUnread(why) => write!(
                f,
                "shutdown skipped, whether the simulator is still on since `capsule up` was not \
                 read: {why}"
            ),
            Step::Capture(e) => write!(f, "capture: {e}"),
            Step::Shutdown(e) => write!(f, "shutdown: {e}"),
            Step::ShutdownRefused(why) => write!(f, "shutdown refused: {why}"),
        }
    }
}

fn joined(first: &Step, later: &[Step]) -> String {
    let said: Vec<String> = std::iter::once(first)
        .chain(later)
        .map(ToString::to_string)
        .collect();
    said.join("; ")
}

/// Why `capsule down` did not take the capsule down.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CapsuleDownError {
    #[error("{0}")]
    Record(#[from] CapsuleStateError),
    /// The runner teardown or the shutdown check refused before capture stopped.
    #[error("capsule down stopped before the capture, the shutdown and the record: {0}")]
    Refused(String),
    /// At least one step did not finish, in the order the steps ran.
    #[error("capsule down did not finish, its record is kept: {}", joined(.first, .later))]
    Unfinished {
        /// The first step that did not finish.
        first: Step,
        /// The steps after it that did not finish either.
        later: Vec<Step>,
    },
}

/// The failure of steps that did not finish; `None` when every one did.
pub(crate) fn unfinished(errors: Vec<Step>) -> Option<CapsuleDownError> {
    let mut errors = errors.into_iter();
    let first = errors.next()?;
    Some(CapsuleDownError::Unfinished {
        first,
        later: errors.collect(),
    })
}

/// What is left to do once the runner has been asked to stop.
#[derive(Debug)]
pub(crate) struct Plan {
    pub stop_capture: bool,
    pub shutdown: bool,
    /// Failures so far; any of them keeps the capsule record.
    pub errors: Vec<Step>,
}

/// `Err` is the refusal to stop with: the runner was not stopped because
/// somebody else's run is on the device, or whose it is could not be
/// read, or a runner session drives the simulator that `gate` was asked
/// about before a shutdown, and nothing after it may happen either.
pub(crate) fn plan_after_runner(
    runner: &Result<(), DownError>,
    verdict: &Teardown,
    gate: impl FnOnce() -> HolderVerdict,
) -> Result<Plan, CapsuleDownError> {
    let mut errors = Vec::new();
    match runner {
        Ok(()) => {}
        Err(DownError::Refused { why, .. }) => return Err(CapsuleDownError::Refused(why.clone())),
        Err(DownError::Failed(why)) => errors.push(Step::Runner(why.clone())),
    }
    let shutdown = match verdict {
        Teardown::Proceed => match gate() {
            HolderVerdict::Proceed => true,
            HolderVerdict::Refuse { mut why } => {
                if let Some((first, rest)) = errors.split_first() {
                    why = format!("{}\n{why}", joined(first, rest));
                }
                return Err(CapsuleDownError::Refused(why));
            }
        },
        Teardown::NotOurs | Teardown::OursButHeld { .. } => false,
        Teardown::Unreadable(why) => {
            errors.push(Step::Ledger(why.clone()));
            false
        }
    };
    Ok(Plan {
        stop_capture: true,
        shutdown,
        errors,
    })
}

/// Reverse `capsule up`: runner down, capture stop, shutdown when the
/// boot row says this machine's smix turned the device on and nobody is
/// on it now, and the record last.
pub(crate) async fn down(udid: &str) -> Result<(), CapsuleDownError> {
    // Idempotent: nothing recorded => noop. A record that exists but
    // cannot be read is an error rather than a noop — tearing down as
    // if nothing were running would leave the runner and the capture
    // behind.
    let records = Records::machine()?;
    let Some(state) = records.read(udid)? else {
        eprintln!("capsule down: {udid} not active");
        return Ok(());
    };
    may_take_down(&state)?;
    let (runner, stopped) = match stop_runner(&state.udid, state.runner_port) {
        Ok(stopped) => (Ok(()), stopped),
        Err(e) => (Err(e), StoppedByMe::default()),
    };
    let boot = the_boot(&state);
    let Plan {
        stop_capture,
        shutdown,
        mut errors,
    } = plan_after_runner(&runner, boot.teardown(), || {
        // asked of this device's own sessions, on whichever port: the one
        // just stopped is told from them by its process, since its port was
        // not asked when another device is recorded there
        unrecorded_holder_gate(&state.udid, &stopped)
    })?;

    if let TheBoot::Unread(why) = &boot {
        errors.push(Step::BootUnread(why.clone()));
    }
    if stop_capture && !state.no_capture {
        let capture_stop_url = format!("{}/api/capture/stop", state.capture_endpoint);
        let body = format!("{{\"udid\":\"{}\"}}", state.udid);
        if let Err(e) = post_json(&capture_stop_url, &body) {
            // 404 / 410 treated as normal (capture is already gone).
            if !e.already_gone() {
                eprintln!("capsule down: capture stop failed: {e}");
                errors.push(Step::Capture(e));
            }
        }
    }

    if shutdown {
        let result = shutdown_after_capture(
            || the_boot(&state),
            || unrecorded_holder_gate(&state.udid, &stopped),
            || shut_down(&state.udid),
        )
        .await;
        match result {
            Ok(None) => crate::sim_shutdown::end_the_keeper(&state.udid),
            Ok(Some(over)) => println!("capsule down: {} {over}", state.udid),
            Err(step) => {
                eprintln!("capsule down: {step}");
                errors.push(step);
            }
        }
    } else {
        println!("capsule down: {} {boot}", state.udid);
    }

    // the record goes only when every step before it finished
    match unfinished(errors) {
        None => {
            records.clear(&state)?;
            Ok(())
        }
        Some(failed) => Err(failed),
    }
}

/// Whether what runs on the simulator is this capsule's. After somebody else
/// took it down and brought another runner up, the record is of a capsule
/// that is over, and the runner is theirs.
fn may_take_down(state: &crate::capsule::CapsuleState) -> Result<(), CapsuleDownError> {
    use smix_capsule::capsule_runner::{is_the_capsule_s, live_runner};
    let udid = &state.udid;
    let live = smix_capsule::runner::machine_leases()
        .and_then(|leases| live_runner(&leases, udid))
        .map_err(|why| CapsuleDownError::Refused(format!("{why}; nothing was stopped")))?;
    match live {
        Some(live) if !is_the_capsule_s(state.runner.as_ref(), &live) => {
            Err(CapsuleDownError::Refused(format!(
                "another runner than this capsule's is running on {udid}: {live}. Nothing was \
                 stopped. It is for whoever owns it to take it down: with the smix that brought \
                 it up, by `smix capsule down --device {udid}` for a capsule and `smix runner \
                 down --device {udid}` for a runner. Then run `smix capsule down` again to end \
                 what is left of this one.",
            )))
        }
        Some(_) | None => Ok(()),
    }
}

/// Turn the simulator off. One that is off already is as asked for.
async fn shut_down(udid: &str) -> Result<(), smix_simctl::DeviceControlError> {
    match smix_simctl::SimctlClient::new().shutdown(udid).await {
        Err(smix_simctl::DeviceControlError::NonZeroExit { stderr, .. })
            if stderr.contains("current state: Shutdown") =>
        {
            Ok(())
        }
        answered => answered,
    }
}

/// Stop the runner of the capsule on `udid`, recorded on `port`.
fn stop_runner(udid: &str, port: u16) -> Result<StoppedByMe, DownError> {
    let leases =
        smix_capsule::runner::machine_leases().map_err(|why| DownError::refused(None, why))?;
    let stopped = smix_capsule::runner::down_bound(&leases, udid, port)?;
    Ok(stopped.by_me())
}

/// The boot `capsule up` made, now that the capsule goes. The simulator can
/// have been on before it, or have been turned off since and on again by
/// somebody else.
#[derive(Debug)]
enum TheBoot {
    /// It is still on; what the device's ledger says to turning it off.
    On(Teardown),
    /// It has ended, whatever is on now.
    Ended,
    /// The record names none.
    None,
    Unread(String),
}

impl TheBoot {
    fn teardown(&self) -> &Teardown {
        match self {
            TheBoot::On(verdict) => verdict,
            TheBoot::Ended | TheBoot::None | TheBoot::Unread(_) => &Teardown::NotOurs,
        }
    }
}

/// What `capsule down` says of a simulator it does not turn off.
impl std::fmt::Display for TheBoot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TheBoot::On(Teardown::OursButHeld { pid }) => {
                write!(f, "is left on: live pid {pid} holds it")
            }
            TheBoot::On(Teardown::Unreadable(_)) => {
                f.write_str("is left on: its ledger was not read")
            }
            TheBoot::On(Teardown::NotOurs | Teardown::Proceed) => {
                f.write_str("is left on: its ledger does not say that smix turned it on")
            }
            TheBoot::Ended => {
                f.write_str("is left as it is: the boot `capsule up` made has ended")
            }
            TheBoot::None => f.write_str(
                "is left as it is: the capsule's record does not say that `capsule up` turned it on",
            ),
            TheBoot::Unread(_) => f.write_str(
                "is left as it is: whether it is still on since `capsule up` was not read",
            ),
        }
    }
}

fn the_boot(state: &crate::capsule::CapsuleState) -> TheBoot {
    let Some(booted) = &state.booted else {
        return TheBoot::None;
    };
    match smix_lease::holder::probe_checked(booted) {
        Ok(live) if live.identity_matches => TheBoot::On(device_teardown(&state.udid)),
        Ok(_) => TheBoot::Ended,
        Err(e) => TheBoot::Unread(e.to_string()),
    }
}

fn device_teardown(udid: &str) -> Teardown {
    match smix_capsule::runner::machine_leases() {
        Ok(leases) => teardown_verdict(smix_lease::store::collect_facts(&leases, udid).as_ref()),
        Err(e) => Teardown::Unreadable(e),
    }
}

/// Shut the simulator down when all is still as it was before the capture was
/// stopped. The boot is given back when it was not, and has ended by itself.
async fn shutdown_after_capture<F>(
    boot: impl FnOnce() -> TheBoot,
    sessions: impl FnOnce() -> HolderVerdict,
    shutdown: impl FnOnce() -> F,
) -> Result<Option<TheBoot>, Step>
where
    F: std::future::Future<Output = Result<(), smix_simctl::DeviceControlError>>,
{
    let verdict = match boot() {
        TheBoot::On(verdict) => verdict,
        over @ (TheBoot::Ended | TheBoot::None) => return Ok(Some(over)),
        TheBoot::Unread(why) => return Err(Step::BootUnread(why)),
    };
    match verdict {
        Teardown::Proceed => {}
        Teardown::NotOurs => {
            return Err(Step::ShutdownRefused(
                "the boot row is no longer ours".into(),
            ));
        }
        Teardown::OursButHeld { pid } => {
            return Err(Step::ShutdownRefused(format!(
                "device held by live pid {pid}"
            )));
        }
        Teardown::Unreadable(why) => return Err(Step::Ledger(why)),
    }
    match sessions() {
        HolderVerdict::Proceed => shutdown().await.map(|()| None).map_err(Step::Shutdown),
        HolderVerdict::Refuse { why } => Err(Step::ShutdownRefused(why)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn shutdown_rechecks_the_lease_and_sessions_after_capture() {
        let permitted_before_capture = plan_after_runner(&Ok(()), &Teardown::Proceed, free);
        assert!(permitted_before_capture.is_ok_and(|plan| plan.shutdown));
        let refuse_lease = shutdown_after_capture(
            || TheBoot::On(Teardown::OursButHeld { pid: 4100 }),
            || panic!("queried sessions on a device the lease already refused"),
            || async { panic!("shut down under a new lease holder") },
        )
        .await;
        assert!(matches!(refuse_lease, Err(Step::ShutdownRefused(why)) if why.contains("4100")));

        let refuse_session = shutdown_after_capture(
            || TheBoot::On(Teardown::Proceed),
            || HolderVerdict::Refuse {
                why: "a new session is driving the simulator".into(),
            },
            || async { panic!("shut down under a new session") },
        )
        .await;
        assert!(
            matches!(refuse_session, Err(Step::ShutdownRefused(why)) if why.contains("new session"))
        );
        shutdown_after_capture(|| TheBoot::On(Teardown::Proceed), free, || async { Ok(()) })
            .await
            .expect("the rechecks allow the stand-in shutdown");
        let unread = shutdown_after_capture(
            || TheBoot::Unread("no table".into()),
            || panic!("queried sessions of a boot that was not read"),
            || async { panic!("shut down a boot that was not read") },
        )
        .await;
        assert!(matches!(unread, Err(Step::BootUnread(why)) if why == "no table"));
    }

    fn free() -> HolderVerdict {
        HolderVerdict::Proceed
    }

    // red when capsule down shuts its simulator down without asking whether
    // a runner session drives it
    #[test]
    fn a_simulator_a_session_drives_stops_capsule_down_before_the_shutdown() {
        let held = || HolderVerdict::Refuse {
            why: "the runner on port 22096 is driven by `xcodebuild` session pid 4100".into(),
        };
        let runner = Err(DownError::Failed("the port forward still answers".into()));
        let plan = plan_after_runner(&runner, &Teardown::Proceed, held);
        let Err(CapsuleDownError::Refused(why)) = &plan else {
            panic!("the shutdown would still run: {plan:?}");
        };
        assert!(
            why.starts_with("runner: the port forward still answers\n"),
            "{why}"
        );
        assert!(why.contains("session pid 4100"), "{why}");
        let not_ours = plan_after_runner(&Ok(()), &Teardown::NotOurs, || {
            panic!("asked about a simulator capsule down does not shut down")
        });
        assert!(not_ours.is_ok_and(|plan| !plan.shutdown));
    }

    #[test]
    fn a_refused_runner_stops_everything_after_it() {
        let refused = Err(DownError::refused(None, "pid 4242 is driving it"));
        let plan = plan_after_runner(&refused, &Teardown::Proceed, free);
        assert!(
            plan.as_ref().is_err_and(|e| e.to_string()
                == "capsule down stopped before the capture, the shutdown and the record: \
                    pid 4242 is driving it"),
            "expected the refusal to end capsule down, got {plan:?}"
        );
    }

    // red when a refusal after the recorded runner was stopped turns into a
    // failure, after which the plan stops the capture and shuts down
    #[test]
    fn a_refusal_after_the_runner_was_stopped_stops_everything_after_it() {
        use smix_capsule::runner::{Unrecorded, end_unrecorded};
        let mut problems = vec!["port 22095 still answers /health after teardown".into()];
        let decided = Unrecorded::Reported(vec![4100]);
        let said = end_unrecorded(
            22095,
            Some("CAPSULE-DEVICE"),
            decided,
            true,
            &mut problems,
            &mut |pid, _| panic!("signalled {pid}"),
        );
        let plan = plan_after_runner(&said.map(|_| ()), &Teardown::Proceed, free);
        let Err(refused) = &plan else {
            panic!("the capture and the shutdown would still run: {plan:?}");
        };
        let said = refused.to_string();
        assert!(
            said.starts_with("capsule down stopped before the capture"),
            "{said}"
        );
        assert!(
            said.contains("still answers") && said.contains("pid 4100"),
            "{said}"
        );
    }

    #[test]
    fn a_stopped_runner_on_a_device_we_booted_stops_capture_and_shuts_down() {
        let plan = plan_after_runner(&Ok(()), &Teardown::Proceed, free).expect("no refusal");
        assert!(plan.stop_capture && plan.shutdown, "{plan:?}");
        assert!(plan.errors.is_empty(), "{plan:?}");
        assert!(unfinished(plan.errors).is_none());
    }

    #[test]
    fn a_device_we_did_not_boot_is_left_on_and_the_record_still_goes() {
        let plan = plan_after_runner(&Ok(()), &Teardown::NotOurs, free).expect("no refusal");
        assert!(!plan.shutdown, "expected no shutdown, got {plan:?}");
        assert!(plan.stop_capture);
        assert!(unfinished(plan.errors).is_none());
    }

    #[test]
    fn a_device_whose_ledger_cannot_be_read_is_left_on_and_the_record_kept() {
        let plan = plan_after_runner(&Ok(()), &Teardown::Unreadable("not JSON".into()), free)
            .expect("no refusal");
        assert!(!plan.shutdown, "expected no shutdown, got {plan:?}");
        assert_eq!(plan.errors.len(), 1, "{plan:?}");
        assert_eq!(
            unfinished(plan.errors).expect("a step").to_string(),
            "capsule down did not finish, its record is kept: shutdown skipped, the \
             device's ledger could not be read: not JSON"
        );
    }

    #[test]
    fn a_failed_capture_stop_still_shuts_down_but_keeps_the_record() {
        let mut plan = plan_after_runner(&Ok(()), &Teardown::Proceed, free).expect("no refusal");
        plan.errors.push(Step::Capture(CaptureError::Status {
            code: 500,
            body: String::new(),
        }));
        assert!(plan.shutdown);
        assert!(
            unfinished(plan.errors).is_some(),
            "expected the record to be kept after a failed step"
        );
    }
}
