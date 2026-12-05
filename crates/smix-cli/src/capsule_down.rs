//! `smix capsule down`: reverse `capsule up` without ending somebody
//! else's run or turning off a device this capsule did not turn on.
//!
//! It used to stop the runner, and when that was refused it went on to
//! stop the capture, shut the simulator down and delete its record
//! anyway. A capsule record does not say who booted the device either;
//! the boot row in the device's ledger does.

use std::path::Path;

use smix_capsule::holder_gate::DownError;

use crate::capsule::{clear_state, post_json, read_state};
use crate::teardown_gate::{Teardown, teardown_verdict};

/// What is left to do once the runner has been asked to stop.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub stop_capture: bool,
    pub shutdown: bool,
    /// Failures so far; any of them keeps the capsule record.
    pub errors: Vec<String>,
}

/// `Err` is the refusal to stop with: the runner was not stopped because
/// somebody else's run is on the device, or whose it is could not be
/// read, and nothing after it may happen either.
pub(crate) fn plan_after_runner(
    runner: &Result<(), DownError>,
    verdict: &Teardown,
) -> Result<Plan, String> {
    let mut errors = Vec::new();
    match runner {
        Ok(()) => {}
        Err(DownError::Refused(why)) => {
            return Err(format!(
                "capsule down stopped before the capture, the shutdown and the record: {why}"
            ));
        }
        Err(DownError::Failed(why)) => errors.push(format!("runner: {why}")),
    }
    let shutdown = match verdict {
        Teardown::Proceed => true,
        Teardown::NotOurs | Teardown::OursButHeld { .. } => false,
        Teardown::Unreadable(why) => {
            errors.push(format!(
                "shutdown skipped, the device's ledger could not be read: {why}"
            ));
            false
        }
    };
    Ok(Plan {
        stop_capture: true,
        shutdown,
        errors,
    })
}

/// The record goes only when every step before it finished.
pub(crate) fn clear_after(errors: &[String]) -> bool {
    errors.is_empty()
}

/// Reverse `capsule up`: runner down, capture stop, shutdown when the
/// boot row says this machine's smix turned the device on and nobody is
/// on it now, and the record last.
pub async fn down(root: &Path, udid: &str) -> Result<(), String> {
    // Idempotent: nothing recorded => noop. A record that exists but
    // cannot be read is an error rather than a noop — tearing down as
    // if nothing were running would leave the runner and the capture
    // behind.
    let Some(state) = read_state(root, udid).map_err(|error| error.to_string())? else {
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
                errors.push(format!("capture: {e}"));
            }
        }
    }

    if shutdown {
        let simctl = smix_simctl::SimctlClient::new();
        if let Err(e) = simctl.shutdown(&state.udid).await {
            eprintln!("capsule down: simctl shutdown failed: {e}");
            errors.push(format!("shutdown: {e}"));
        } else {
            crate::sim_shutdown::end_the_keeper(&state.udid);
        }
    } else {
        println!("capsule down: {} left running ({verdict:?})", state.udid);
    }

    if clear_after(&errors) {
        clear_state(root, udid).map_err(|error| error.to_string())?;
        Ok(())
    } else {
        Err(format!(
            "capsule down did not finish, its record is kept: {}",
            errors.join("; ")
        ))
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
            plan.as_ref().is_err_and(|e| e.contains("pid 4242")),
            "expected the refusal to end capsule down, got {plan:?}"
        );
    }

    #[test]
    fn a_stopped_runner_on_a_device_we_booted_stops_capture_and_shuts_down() {
        let plan = plan_after_runner(&Ok(()), &Teardown::Proceed).expect("no refusal");
        assert_eq!(
            plan,
            Plan {
                stop_capture: true,
                shutdown: true,
                errors: Vec::new()
            }
        );
        assert!(clear_after(&plan.errors));
    }

    #[test]
    fn a_device_we_did_not_boot_is_left_on_and_the_record_still_goes() {
        let plan = plan_after_runner(&Ok(()), &Teardown::NotOurs).expect("no refusal");
        assert!(!plan.shutdown, "expected no shutdown, got {plan:?}");
        assert!(plan.stop_capture);
        assert!(clear_after(&plan.errors));
    }

    #[test]
    fn a_device_whose_ledger_cannot_be_read_is_left_on_and_the_record_kept() {
        let plan = plan_after_runner(&Ok(()), &Teardown::Unreadable("not JSON".into()))
            .expect("no refusal");
        assert!(!plan.shutdown, "expected no shutdown, got {plan:?}");
        assert!(!clear_after(&plan.errors), "{plan:?}");
    }

    #[test]
    fn a_failed_capture_stop_still_shuts_down_but_keeps_the_record() {
        let mut plan = plan_after_runner(&Ok(()), &Teardown::Proceed).expect("no refusal");
        plan.errors.push("capture: status=500".into());
        assert!(plan.shutdown);
        assert!(
            !clear_after(&plan.errors),
            "expected the record to be kept after a failed step"
        );
    }
}
