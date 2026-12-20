//! The runner `runner down` is about to stop, read before the stop and after.

use super::by_device::{Ended, Now, stopped_by_device};
use super::{Object, changes, device, known_before, leases, looked, row, stopped};
use super::{Verified, recorded_runner, stopped_on_android};
use crate::RunPlatform;
use smix_capsule::runner_rows::{RowKind, live_on_port_except, recorded_forward};
use smix_lease::ProcIdentity;

/// The runner `runner down` is about to stop: its device when one was
/// named or the ledger names one, and the port it answers on.
pub(crate) struct Runner {
    pub(crate) id: Option<String>,
    pub(crate) port: Option<u16>,
    /// Whether the command line named the device.
    named: bool,
    /// Why the ledger could not say what was recorded before the stop.
    unread: Option<String>,
    /// The process that was recorded: the runner's, or the forward's on a
    /// named device with no runner.
    was: Option<(RowKind, ProcIdentity)>,
}

impl Runner {
    /// Read before the stop, since the stop deletes the row that says it.
    pub(crate) fn before(id: Option<&str>, port: Option<u16>) -> Self {
        let (recorded, mut unread) = match row(id, port) {
            Ok(recorded) => (recorded, None),
            Err(e) => (None, Some(e)),
        };
        let was = match (&recorded, id, &unread) {
            (Some((_, _, proc)), _, _) => Some((RowKind::Runner, proc.clone())),
            (None, Some(id), None) => match leases().and_then(|l| recorded_forward(&l, id)) {
                Ok(forward) => forward.map(|(_, proc)| (RowKind::PortForward, proc)),
                Err(e) => {
                    unread = Some(e);
                    None
                }
            },
            (None, _, _) => None,
        };
        Self {
            id: id
                .map(str::to_string)
                .or_else(|| recorded.as_ref().map(|(id, _, _)| id.clone())),
            port: port.or(recorded.map(|(_, port, _)| port)),
            named: id.is_some(),
            unread,
            was,
        }
    }

    /// What the ledger and the host's port say after the stop.
    pub(crate) fn host_side(&self, platform: RunPlatform) -> (Option<Object>, Verified) {
        let by = if self.named { self.id.as_deref() } else { None };
        let health = smix_capsule::runner::read_health;
        let (after, verified) = match (platform, by, self.port) {
            (RunPlatform::Ios, Some(id), Some(port)) => {
                stopped_by_device(id, port, self.ended(), now(id, port), health)
            }
            (RunPlatform::Ios | RunPlatform::Android, _, _) => {
                let recorded = row(by, self.port).map(|r| r.map(|(_, port, _)| port));
                stopped(self.port, recorded, health)
            }
        };
        (after, known_before(self.unread.as_deref(), verified))
    }

    /// Whether the process recorded before the stop still runs.
    fn ended(&self) -> Option<Ended> {
        self.was.as_ref().map(|(what, proc)| Ended {
            what: *what,
            pid: proc.pid,
            runs: smix_lease::holder::probe_checked(proc)
                .map(|probe| probe.pid_exists && probe.identity_matches)
                .map_err(|e| e.to_string()),
        })
    }

    /// `runner down` stopped the Android runner on `serial`.
    pub(crate) async fn stopped_on_android(self, serial: &str) {
        // the process ends a moment after the force-stop has returned
        let look = || smix_capsule::runner_android::runner_running(serial);
        let (running, took) = looked::last_two(looked::until(look, |running| !*running).await);
        let host_side = self.host_side(RunPlatform::Android);
        let (after, verified) = stopped_on_android(serial, host_side, running);
        changes::RUNNER_DOWN
            .done(device(serial), verified)
            .after_read(after.as_ref())
            .looked(took)
            .print();
    }
}

/// What the ledgers say of `id` and of its port after the stop.
fn now(id: &str, port: u16) -> Result<Now, String> {
    let leases = leases()?;
    Ok(Now {
        runner: recorded_runner(&leases, id)?.map(|(port, _)| port),
        forward: recorded_forward(&leases, id)?.map(|(_, proc)| proc.pid),
        beside: live_on_port_except(&leases, port, id).first(),
    })
}
