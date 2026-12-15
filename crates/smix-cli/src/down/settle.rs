//! Step 1 of `smix down`: close what each device ledger records.

use super::held::simulator_refusal;
use super::*;
use smix_capsule::reconcile::{
    Outcome, execute_guarded_action_with_runner_stops, execute_with_runner_stops,
};
use smix_capsule::shutdown_gate::{StoppedByMe, unrecorded_holder_gate};
use smix_lease::{CleanupAction, Lease, store::LeaseDir};

/// A ledger stopped just before its iOS shutdown, in case the runner port
/// refuses teardown without being able to identify its simulator.
pub(super) struct Pending<'a> {
    id: &'a str,
    lease: &'a Lease,
    remaining: Vec<CleanupAction>,
    stopped: StoppedByMe,
    clean: bool,
}

pub(super) fn settle_ledger<'a>(
    leases: &LeaseDir,
    id: &'a str,
    lease: &'a Lease,
    problems: &mut Vec<String>,
    skip: &mut Skip,
) -> Option<Pending<'a>> {
    let mut cleanup = smix_lease::plan_cleanup(lease);
    if cleanup.is_empty() {
        println!("  {id}: nothing owed");
    }
    let remaining = defer_simulator_shutdown(&mut cleanup);
    let mut pending = Pending {
        id,
        lease,
        remaining,
        stopped: StoppedByMe::default(),
        clean: true,
    };
    if pending.close(leases, &cleanup, problems, skip) {
        return None;
    }
    if pending.remaining.is_empty() {
        pending.finish(leases, problems, skip);
        None
    } else {
        Some(pending)
    }
}

fn defer_simulator_shutdown(cleanup: &mut Vec<CleanupAction>) -> Vec<CleanupAction> {
    let first_ios_shutdown = cleanup.iter().position(|action| {
        matches!(action, CleanupAction::ShutdownSim { udid }
            if !smix_simctl::registry::is_emulator_serial(udid))
    });
    first_ios_shutdown.map_or_else(Vec::new, |index| cleanup.split_off(index))
}

impl Pending<'_> {
    pub(super) fn resume(self, leases: &LeaseDir, problems: &mut Vec<String>, skip: &mut Skip) {
        resume_if_allowed(self.id, skip, |skip| {
            let mut pending = self;
            let remaining = std::mem::take(&mut pending.remaining);
            if !pending.close(leases, &remaining, problems, skip) {
                pending.finish(leases, problems, skip);
            }
        });
    }

    fn finish(self, leases: &LeaseDir, problems: &mut Vec<String>, skip: &mut Skip) {
        let Self {
            id, lease, clean, ..
        } = self;
        if !clean {
            println!("  {id}: some closes failed — ledger kept so they stay visible");
            return;
        }
        if !may_act(leases, id, problems) {
            skip.add_device(id);
            return;
        }
        if let Some(why) = changed_holder(leases, id, lease) {
            report_problem(problems, why);
            skip.add_device(id);
            return;
        }
        match smix_capsule::runner::forget_after_cleanup(leases, id, lease) {
            Ok(true) => {}
            Ok(false) => {
                skip.add_device(id);
                report_problem(problems, format!("{id}: replacement ledger kept"));
            }
            Err(e) => {
                skip.add_device(id);
                eprintln!("  {id}: ledger not updated: {e}");
            }
        }
    }

    fn close(
        &mut self,
        leases: &LeaseDir,
        actions: &[CleanupAction],
        problems: &mut Vec<String>,
        skip: &mut Skip,
    ) -> bool {
        let Self {
            id, lease, stopped, ..
        } = self;
        let left_alone = std::cell::Cell::new(false);
        let outcomes = execute_with_runner_stops(actions, stopped, |action, stopped| {
            let shuts_down = matches!(action, CleanupAction::ShutdownSim { .. });
            let authorize = |actual: &str| cleanup_refusal(leases, id, lease, actual, &left_alone);
            let recheck = |actual: &str| {
                authorize(actual)
                    .or_else(|| shuts_down.then(|| boot_row_refusal(leases, id, lease))?)
            };
            let gate = |device: &str| unrecorded_holder_gate(device, stopped);
            let before_action = authorize(id).or_else(|| {
                shuts_down
                    .then(|| simulator_refusal(|| boot_row_refusal(leases, id, lease), id, &gate))?
            });
            match before_action {
                Some(why) => Outcome::Refused(why),
                None => execute_guarded_action_with_runner_stops(action, id, &recheck, stopped),
            }
        });
        self.clean &= outcomes.iter().all(Outcome::is_clean);
        for outcome in &outcomes {
            println!("  {id}: {}", outcome.line());
        }
        if left_alone.get() {
            skip.add_device(id);
            println!("  {id}: left alone — ledger kept");
            return true;
        }
        if let Some(Outcome::Refused(why)) = outcomes.last() {
            report_problem(problems, why.clone());
            skip.add_device(id);
            return true;
        }
        false
    }
}

fn resume_if_allowed(id: &str, skip: &mut Skip, resume: impl FnOnce(&mut Skip)) {
    if let Some(why) = skip.why(id) {
        println!("  {id}: {why} — ledger kept");
        return;
    }
    resume(skip);
}

fn cleanup_refusal(
    leases: &smix_lease::store::LeaseDir,
    id: &str,
    lease: &smix_lease::Lease,
    actual: &str,
    left_alone: &std::cell::Cell<bool>,
) -> Option<String> {
    if !lease.device_id.eq_ignore_ascii_case(id) {
        return Some(format!(
            "{id}: the ledger records device {}",
            lease.device_id
        ));
    }
    if !actual.eq_ignore_ascii_case(id) {
        return Some(format!(
            "{id}: the port now leads to {actual}, not the ledger device {id}"
        ));
    }
    match device_refusal(leases, id) {
        Ok(None) => changed_holder(leases, id, lease),
        Ok(Some(why)) => {
            left_alone.set(true);
            Some(why)
        }
        Err(why) => Some(why),
    }
}

fn boot_row_refusal(
    leases: &smix_lease::store::LeaseDir,
    id: &str,
    expected: &smix_lease::Lease,
) -> Option<String> {
    match smix_lease::store::read(leases, id) {
        Ok(Some(current))
            if same_lease(&current, expected) && smix_lease::may_shut_down(Some(&current)) =>
        {
            None
        }
        Ok(_) => Some(format!(
            "{id}: the boot row or its lease changed after enumeration"
        )),
        Err(e) => Some(unreadable_refusal(leases, id, &e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_capsule::holder_gate::DownError;
    use smix_lease::ProcIdentity;

    const X: &str = "0F0F0F0F-DDDD-0000-0000-000000000001";
    const Y: &str = "0F0F0F0F-DDDD-0000-0000-000000000002";

    #[test]
    fn a_ledger_pauses_at_its_ios_shutdown_without_reordering_closes() {
        let proc = ProcIdentity {
            pid: 4100,
            started_at: "Tue Dec 15 09:00:00 2026".into(),
            cmd: "test fixture".into(),
        };
        let mut plan = vec![
            CleanupAction::StopRecording {
                path: "recording.mov".into(),
                proc: proc.clone(),
            },
            CleanupAction::StopRunner {
                port: 22096,
                proc: proc.clone(),
            },
            CleanupAction::ShutdownSim { udid: X.into() },
            CleanupAction::StopPortForward {
                local_port: 22097,
                proc,
            },
        ];
        let remaining = defer_simulator_shutdown(&mut plan);
        assert!(
            matches!(
                plan.as_slice(),
                [
                    CleanupAction::StopRecording { .. },
                    CleanupAction::StopRunner { port: 22096, .. }
                ]
            ),
            "{plan:?}"
        );
        assert!(
            matches!(remaining.as_slice(), [CleanupAction::ShutdownSim { udid }, CleanupAction::StopPortForward { local_port: 22097, .. }] if udid == X),
            "{remaining:?}"
        );

        let mut android = vec![CleanupAction::ShutdownSim {
            udid: "emulator-6554".into(),
        }];
        assert!(defer_simulator_shutdown(&mut android).is_empty());
        assert!(
            matches!(android.as_slice(), [CleanupAction::ShutdownSim { udid }] if udid == "emulator-6554")
        );
    }

    #[test]
    fn an_unnamed_runner_refusal_blocks_the_pending_ledger_shutdowns() {
        let mut skip = Skip::default();
        let mut resumed = Vec::new();
        skip.add(&DownError::refused(Some(X), "pid 4100 drives it"));
        for id in [X, Y] {
            resume_if_allowed(id, &mut skip, |_| resumed.push(id));
        }
        assert_eq!(resumed, [Y]);

        skip.add(&DownError::refused(None, "the runner ledger was not read"));
        for id in [X, Y] {
            resume_if_allowed(id, &mut skip, |_| resumed.push(id));
        }
        assert_eq!(resumed, [Y], "no iOS ledger shutdowns resume");
    }
}
