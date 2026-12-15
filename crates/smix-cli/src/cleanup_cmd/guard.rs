//! Authorize each close against the scope and the lease at the point of use.

use smix_capsule::reconcile::{self, Outcome};
use smix_lease::store::{self, LeaseDir};
use smix_lease::{CleanupAction, Lease};
use std::cell::{Cell, RefCell};

/// The expected lease this plan was built from.
pub(crate) struct Guard<'a> {
    pub(crate) leases: &'a LeaseDir,
    pub(crate) id: &'a str,
    lease: &'a Lease,
    runner_closed: Cell<bool>,
    /// The runners this guard's closes stopped, for the shutdown after them.
    stopped: RefCell<smix_capsule::shutdown_gate::StoppedByMe>,
}

/// A scope refusal is a retained device in batch commands and exit 7 for
/// a direct reconcile. An existing per-device refusal keeps its meaning.
pub(crate) enum Stopped {
    Scope(String, Option<Box<reconcile::CloseFailure>>),
    Lease(String),
}

impl Stopped {
    fn why(&self) -> &str {
        match self {
            Self::Scope(why, _) | Self::Lease(why) => why,
        }
    }
}

impl<'a> Guard<'a> {
    pub(crate) fn new(leases: &'a LeaseDir, id: &'a str, lease: &'a Lease) -> Self {
        Self {
            leases,
            id,
            lease,
            runner_closed: Cell::new(false),
            stopped: RefCell::default(),
        }
    }

    pub(crate) fn check(&self, action: &CleanupAction) -> Result<(), Stopped> {
        if let Some(why) = scope_refusal(self.id, Some(action)) {
            return Err(Stopped::Scope(why, None));
        }
        self.require_current_lease()
    }

    fn require_current_lease(&self) -> Result<(), Stopped> {
        if !self.check_lease()? {
            return Err(Stopped::Lease(format!(
                "{}: its ledger disappeared during cleanup",
                self.id
            )));
        }
        Ok(())
    }

    /// A lower-level close can remove its own row. An absent ledger is
    /// fine here, but a replacement must not be forgotten.
    pub(crate) fn before_forget(&self, actions: &[CleanupAction]) -> Result<(), Stopped> {
        if let Some(why) = plan_scope_refusal(self.id, actions) {
            return Err(Stopped::Scope(why, None));
        }
        self.check_lease()?;
        Ok(())
    }

    fn check_lease(&self) -> Result<bool, Stopped> {
        let current = store::read(self.leases, self.id).map_err(|e| {
            Stopped::Lease(format!("{}: its ledger could not be read: {e}", self.id))
        })?;
        let Some(current) = current else {
            return Ok(false);
        };
        if current.device_id != self.id
            || current.holder != self.lease.holder
            || current.acquired_at != self.lease.acquired_at
            || current.heartbeat_at != self.lease.heartbeat_at
        {
            return Err(Stopped::Lease(format!(
                "{}: its device identity, holder or heartbeat changed during cleanup",
                self.id
            )));
        }
        Ok(true)
    }

    pub(crate) fn close(&self, action: &CleanupAction) -> Result<Outcome, Stopped> {
        if let Some(why) = scope_refusal(self.id, Some(action)) {
            return Err(Stopped::Scope(why, None));
        }
        if let CleanupAction::StopPortForward { local_port, proc } = action
            && self.runner_closed.get()
            && !self.check_lease()?
            && smix_lease::holder::probe_checked(proc)
                .is_ok_and(|p| !p.pid_exists || !p.identity_matches)
        {
            return Ok(Outcome::AlreadyGone(format!(
                "runner cleanup already cleared the recorded port forward on {local_port}"
            )));
        }
        self.require_current_lease()?;
        let stopped = RefCell::new(None);
        let outcome = reconcile::execute_guarded_action_with_runner_stops(
            action,
            self.id,
            &|actual| {
                let why = self.check_actual_target(actual).err()?;
                let message = why.why().to_owned();
                stopped.replace(Some(why));
                Some(message)
            },
            &mut self.stopped.borrow_mut(),
        );
        match (stopped.into_inner(), outcome) {
            (Some(Stopped::Scope(why, _)), Outcome::Failed(failed)) => {
                Err(Stopped::Scope(why, Some(Box::new(failed))))
            }
            (Some(Stopped::Lease(why)), Outcome::Failed(failed)) => {
                Err(Stopped::Lease(format!("{failed}; {why}")))
            }
            (Some(stopped), _) => Err(stopped),
            (None, outcome) => {
                if let CleanupAction::StopRunner { .. } = action
                    && matches!(outcome, Outcome::Closed(_))
                {
                    self.runner_closed.set(true);
                }
                Ok(outcome)
            }
        }
    }

    fn check_actual_target(&self, actual: &str) -> Result<(), Stopped> {
        if let Some(why) = scope_refusal(actual, None) {
            return Err(Stopped::Scope(why, None));
        }
        if !self.id.eq_ignore_ascii_case(actual) {
            return Err(Stopped::Lease(format!(
                "{}: its runner port now belongs to {actual}",
                self.id
            )));
        }
        self.require_current_lease()
    }

    /// Run the existing close sequence, with scope retention reported apart
    /// from attempted closes and their failures.
    pub(crate) fn execute(&self, actions: &[CleanupAction]) -> (Vec<Outcome>, Option<String>) {
        let mut scope = None;
        let mut earlier_failure = None;
        let mut outcomes = reconcile::execute_with(actions, |action| match self.close(action) {
            Ok(outcome) => outcome,
            Err(Stopped::Lease(why)) => Outcome::Refused(why),
            Err(Stopped::Scope(why, failed)) => {
                let refusal = Outcome::Refused(why.clone());
                scope = Some(why);
                earlier_failure = failed;
                refusal
            }
        });
        if scope.is_some() {
            outcomes.pop(); // the synthesized refusal only stops execute_with
            outcomes.extend(earlier_failure.map(|failure| Outcome::Failed(*failure)));
        }
        (outcomes, scope)
    }
}

/// Some rows name the serial themselves. Check that target too, so a
/// scope covering it still applies if the ledger is filed under another
/// name.
fn action_target(action: &CleanupAction) -> Option<&str> {
    match action {
        CleanupAction::StopAndroidRunner { serial, .. }
        | CleanupAction::RemoveReversePort { serial, .. } => Some(serial),
        CleanupAction::RestoreEnvironment { device_id, .. } => Some(device_id),
        CleanupAction::ShutdownSim { udid } => Some(udid),
        CleanupAction::CannotClose { .. }
        | CleanupAction::StopRecording { .. }
        | CleanupAction::StopRunner { .. }
        | CleanupAction::StopSupervisor { .. }
        | CleanupAction::StopPortForward { .. } => None,
    }
}

pub(crate) fn scope_refusal(id: &str, action: Option<&CleanupAction>) -> Option<String> {
    match action {
        Some(action) => plan_scope_refusal(id, std::slice::from_ref(action)),
        None => crate::scope_lease::refusal(&[id.to_string()]),
    }
}

pub(crate) fn plan_scope_refusal(id: &str, actions: &[CleanupAction]) -> Option<String> {
    use smix_capsule::runner_state::{Lookup, find};
    let mut targets = std::iter::once(id)
        .chain(
            actions
                .iter()
                .filter_map(action_target)
                .filter(|target| *target != id),
        )
        .map(str::to_owned)
        .collect::<Vec<_>>();
    for action in actions {
        if let CleanupAction::StopRunner { port, .. } = action
            && let Ok(leases) = smix_capsule::runner::machine_leases()
        {
            match find(&leases, Lookup::Port(*port)) {
                Ok(Some(runner)) => targets.push(runner.udid),
                Ok(None) => {
                    if let Ok(devices) =
                        smix_capsule::holder_gate::ios_forward_devices(&leases, *port)
                    {
                        targets.extend(devices);
                    }
                }
                Err(_) => {}
            }
        }
    }
    crate::scope_lease::refusal(&targets)
}
