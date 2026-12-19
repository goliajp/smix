//! The runner a supervisor watches, and what it does when that one stops
//! answering.

use super::{
    BringUpAttempter, CycleError, CycleTrigger, HEALTH_FAILURE_LIMIT, RealBringUp, RunnerState,
    SuperviseError, Supervisor, collect_log_context, cycle_recorded, cycle_with, machine_leases,
    print_cycled_event, probe_health,
};
use crate::runner_rows::{Beside, live_on_port_except};
use crate::runner_state::{Lookup, find};
use smix_lease::store::LeaseDir;
use std::path::{Path, PathBuf};

/// Host-side XCTest supervisor.
///
/// Tails the runner log at `.smix/runner/runner-<UDID>.log` and looks
/// for interrupt patterns (`** TEST INTERRUPTED **`,
/// `SchemeActionResultOperation started unexpectedly`). On match:
/// invokes [`cycle`](super::cycle) to tear the runner down and bring it
/// back up on the same device/port/bundle. Session persistence preserves
/// the client's `Session-Id` across the cycle.
///
/// Backoff: at most one cycle per 60 s (a spurious hit during boot is
/// common). If 5 cycles fire inside 10 minutes the supervisor exits
/// non-zero so a monitoring layer can escalate.
///
/// Runs foreground; SIGINT / SIGTERM to the supervisor cleanly shuts
/// it down. `smix runner down` invoked separately still tears the
/// runner itself down.
pub fn supervise(
    root: &Path,
    port: u16,
    runner_project: Option<&Path>,
) -> Result<(), SuperviseError> {
    watch(root, Lookup::Port(port), runner_project)
}

/// [`supervise`] for the runner `udid`'s own ledger records. Ends, having
/// asked the port nothing, once that ledger records no runner or one on
/// another port, or once another iOS device is recorded on this one.
pub fn supervise_device(
    root: &Path,
    udid: &str,
    runner_project: Option<&Path>,
) -> Result<(), SuperviseError> {
    watch(root, Lookup::Device(udid), runner_project)
}

fn watch(root: &Path, by: Lookup<'_>, runner_project: Option<&Path>) -> Result<(), SuperviseError> {
    let leases = machine_leases().map_err(SuperviseError::NoLedgers)?;
    let (st, log) = attach(&leases, by)?;
    let mut state = Supervisor {
        position: std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0),
        ..Default::default()
    };
    let watched = Watched {
        leases: &leases,
        root,
        runner_project,
        device: match by {
            Lookup::Device(udid) => Some(udid),
            Lookup::Port(_) => None,
        },
        port: st.port,
        log,
    };
    loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        watched.poll(&mut state, &mut RealBringUp)?;
    }
}

fn attach(leases: &LeaseDir, by: Lookup<'_>) -> Result<(RunnerState, PathBuf), SuperviseError> {
    let st = find(leases, by)
        .map_err(SuperviseError::RunnerUnread)?
        .ok_or_else(|| match by {
            Lookup::Port(port) => SuperviseError::NotRecorded(port),
            Lookup::Device(udid) => SuperviseError::DeviceNotRecorded(udid.to_string()),
        })?;
    let log = crate::runner_log::runner_output(&st).map_err(SuperviseError::NoLog)?;
    println!(
        "smix runner supervise: attached\n  udid={} port={} log={}",
        st.udid,
        st.port,
        log.display()
    );
    Ok((st, log))
}

/// The runner a supervisor attached to.
struct Watched<'a> {
    leases: &'a LeaseDir,
    root: &'a Path,
    runner_project: Option<&'a Path>,
    /// The device it was started for; `None` when only a port was named.
    device: Option<&'a str>,
    port: u16,
    log: PathBuf,
}

impl Watched<'_> {
    /// One turn of the loop: the port when it is due, then the log.
    fn poll(
        &self,
        state: &mut Supervisor,
        attempter: &mut dyn BringUpAttempter,
    ) -> Result<(), SuperviseError> {
        if state.probe_due() && state.health_trigger(self.answers()?) {
            let now = std::time::Instant::now();
            if state.may_cycle(now, &CycleTrigger::Health)? {
                let reason = format!("health-unreachable x{HEALTH_FAILURE_LIMIT}");
                self.cycle(&reason, &[], attempter)?;
                state.cycled(now);
            }
        }
        for marker in state.markers(&self.log) {
            let now = std::time::Instant::now();
            let hit = CycleTrigger::XcodebuildLog {
                line: marker.clone(),
            };
            if state.may_cycle(now, &hit)? {
                let context = collect_log_context(&self.log, &marker, 5);
                self.cycle(&marker, &context, attempter)?;
                state.cycled(now);
                break;
            }
        }
        Ok(())
    }

    fn answers(&self) -> Result<bool, SuperviseError> {
        if let Some(udid) = self.device {
            self.own_runner(udid)?;
        }
        Ok(probe_health(self.port))
    }

    fn cycle(
        &self,
        reason: &str,
        context: &[String],
        attempter: &mut dyn BringUpAttempter,
    ) -> Result<(), SuperviseError> {
        let own = self.device.map(|udid| self.own_runner(udid)).transpose()?;
        // a cycle is refused over an unread ledger too, and then none is told
        if let Some(st) = &own
            && let Some(beside) = live_on_port_except(self.leases, st.port, &st.udid).first()
        {
            return Err(self.shared(&beside, &st.udid));
        }
        print_cycled_event(reason, context);
        let (leases, root, project) = (self.leases, self.root, self.runner_project);
        match own {
            Some(st) => cycle_recorded(attempter, leases, root, st, project, None),
            None => cycle_with(attempter, leases, root, self.port, project),
        }
        .map_err(SuperviseError::Cycle)
    }

    /// The runner `udid`'s ledger records now, as long as it is on the port
    /// this supervisor attached to and no other device's is.
    fn own_runner(&self, udid: &str) -> Result<RunnerState, SuperviseError> {
        let port = self.port;
        let st = find(self.leases, Lookup::Device(udid))
            .map_err(SuperviseError::RunnerUnread)?
            .ok_or_else(|| SuperviseError::DeviceNotRecorded(udid.to_string()))?;
        if st.port != port {
            return Err(SuperviseError::MovedPort {
                udid: udid.to_string(),
                watched: port,
                recorded: st.port,
            });
        }
        if let Some(other) = live_on_port_except(self.leases, port, udid).row() {
            return Err(self.shared(&Beside::Row(other.clone()), udid));
        }
        Ok(st)
    }

    fn shared(&self, beside: &Beside, udid: &str) -> SuperviseError {
        SuperviseError::Cycle(CycleError::PortShared {
            port: self.port,
            message: beside.cycle_refusal(self.leases, self.port, udid),
        })
    }
}
