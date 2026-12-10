//! `smix capsule down`: reverse `capsule up` without ending somebody
//! else's run or turning off a device this capsule did not turn on.
//!
//! It used to stop the runner, and when that was refused it went on to
//! stop the capture, shut the simulator down and delete its record
//! anyway. A capsule record does not say who booted the device either;
//! the boot row in the device's ledger does.

use std::path::Path;

use smix_capsule::holder_gate::DownError;

use crate::capsule::{CapsuleStateError, CaptureError, clear_state, post_json, read_state};
use crate::teardown_gate::{Teardown, teardown_verdict};

/// One step of `capsule down` that did not finish.
#[derive(Debug)]
pub(crate) enum Step {
    /// The runner's teardown was attempted and did not finish; its words.
    Runner(String),
    /// The device's ledger could not be read, so it was not shut down.
    Ledger(String),
    Capture(CaptureError),
    Shutdown(smix_simctl::DeviceControlError),
}

impl Step {
    /// What `capsule down --json` calls this step in its `steps` list.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Step::Runner(_) => "runner",
            Step::Ledger(_) => "ledger",
            Step::Capture(_) => "capture",
            Step::Shutdown(_) => "shutdown",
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
            Step::Capture(e) => write!(f, "capture: {e}"),
            Step::Shutdown(e) => write!(f, "shutdown: {e}"),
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
    /// The runner was not stopped, and nothing after it was tried.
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
/// read, and nothing after it may happen either.
pub(crate) fn plan_after_runner(
    runner: &Result<(), DownError>,
    verdict: &Teardown,
) -> Result<Plan, CapsuleDownError> {
    let mut errors = Vec::new();
    match runner {
        Ok(()) => {}
        Err(DownError::Refused(why)) => return Err(CapsuleDownError::Refused(why.clone())),
        Err(DownError::Failed(why)) => errors.push(Step::Runner(why.clone())),
    }
    let shutdown = match verdict {
        Teardown::Proceed => true,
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
pub(crate) async fn down(root: &Path, udid: &str) -> Result<(), CapsuleDownError> {
    // Idempotent: nothing recorded => noop. A record that exists but
    // cannot be read is an error rather than a noop — tearing down as
    // if nothing were running would leave the runner and the capture
    // behind.
    let Some(state) = read_state(root, udid)? else {
        eprintln!("capsule down: {udid} not active");
        return Ok(());
    };
    let runner = smix_capsule::runner::down(state.runner_port);
    let verdict = match smix_capsule::runner::machine_leases() {
        Ok(leases) => {
            teardown_verdict(smix_lease::store::collect_facts(&leases, &state.udid).as_ref())
        }
        Err(e) => Teardown::Unreadable(e),
    };
    let Plan {
        stop_capture,
        shutdown,
        mut errors,
    } = plan_after_runner(&runner, &verdict)?;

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
        let simctl = smix_simctl::SimctlClient::new();
        if let Err(e) = simctl.shutdown(&state.udid).await {
            eprintln!("capsule down: simctl shutdown failed: {e}");
            errors.push(Step::Shutdown(e));
        } else {
            crate::sim_shutdown::end_the_keeper(&state.udid);
        }
    } else {
        println!("capsule down: {} left running ({verdict:?})", state.udid);
    }

    // the record goes only when every step before it finished
    match unfinished(errors) {
        None => {
            clear_state(root, udid)?;
            Ok(())
        }
        Some(failed) => Err(failed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_runner_stops_everything_after_it() {
        let refused = Err(DownError::Refused("pid 4242 is driving it".into()));
        let plan = plan_after_runner(&refused, &Teardown::Proceed);
        assert!(
            plan.as_ref().is_err_and(|e| e.to_string()
                == "capsule down stopped before the capture, the shutdown and the record: \
                    pid 4242 is driving it"),
            "expected the refusal to end capsule down, got {plan:?}"
        );
    }

    #[test]
    fn a_stopped_runner_on_a_device_we_booted_stops_capture_and_shuts_down() {
        let plan = plan_after_runner(&Ok(()), &Teardown::Proceed).expect("no refusal");
        assert!(plan.stop_capture && plan.shutdown, "{plan:?}");
        assert!(plan.errors.is_empty(), "{plan:?}");
        assert!(unfinished(plan.errors).is_none());
    }

    #[test]
    fn a_device_we_did_not_boot_is_left_on_and_the_record_still_goes() {
        let plan = plan_after_runner(&Ok(()), &Teardown::NotOurs).expect("no refusal");
        assert!(!plan.shutdown, "expected no shutdown, got {plan:?}");
        assert!(plan.stop_capture);
        assert!(unfinished(plan.errors).is_none());
    }

    #[test]
    fn a_device_whose_ledger_cannot_be_read_is_left_on_and_the_record_kept() {
        let plan = plan_after_runner(&Ok(()), &Teardown::Unreadable("not JSON".into()))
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
        let mut plan = plan_after_runner(&Ok(()), &Teardown::Proceed).expect("no refusal");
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
