//! The gate: actions that change a device, reachable only by holding a
//! lease on it.
//!
//! [`DeviceControl`] treats `screenshot` and `keychain_reset` as the same
//! kind of thing — two methods on one trait, either callable by whoever
//! holds it. `ACTION_LEVELS` writes down that they are not, but a table
//! only describes; it cannot stop anything. This does.
//!
//! Everything classed `Device` or `Destructive` lives on [`Leased`], and
//! the only way to get a `Leased` is to take the device's lease. A caller
//! holding the bare trait can still read the screen and drive the app —
//! and cannot wipe a keychain.
//!
//! The bare-trait methods are not removed: they are published API, and
//! removing them is a major-version change rather than something to do on
//! the way past. They are deprecated in favour of this, which is what a
//! deprecation is for.

use std::path::Path;

use smix_lease::store::LeaseDir;
use smix_lease::{Admission, CleanupExecutor, CleanupReport, store};
use smix_simctl::DeviceControlError;

use crate::device_control::{DeviceControl, Permission, PermissionAction};

/// Why the gate would not open.
#[derive(Debug, thiserror::Error)]
pub enum AdmissionError {
    /// Somebody else is using the device. Named, not merely refused: a
    /// caller told "busy" can do nothing with that, and a person told
    /// which pid holds it can.
    #[error(
        "device {device_id} is in use by pid {holder_pid} ({holder_cmd}), held since \
         {acquired_at}{}\n\
         {}, or run `smix lease status --device {device_id}` to see what it has \
         open.{}",
        idle_clause(*.idle_secs),
        wait_clause(caller()),
        mcp_clause(caller(), .holder_cmd)
    )]
    InUse {
        /// The device.
        device_id: String,
        /// Who holds it.
        holder_pid: u32,
        /// What they are running.
        holder_cmd: String,
        /// Since when (RFC3339).
        acquired_at: String,
        /// Seconds since the holder last wrote to the ledger. An MCP
        /// server writes it as it serves commands; a `smix run` only when
        /// it starts. `None` when the ledger's time does not parse.
        idle_secs: Option<u64>,
    },
    /// The previous holder died, and what it left is not a service that
    /// can be adopted. Distinct from [`AdmissionError::InUse`] because
    /// "wait for it to finish" is advice about a process, and there is no
    /// process to wait for.
    ///
    /// Two things can be there, and the message names both rather than
    /// guessing one: a recording (the one kind of row `is_service` says
    /// no to), or a row this smix cannot read. It used to say "a
    /// recording" outright, and said it about a device on which nothing
    /// was recording when a row kind was left unclassified.
    #[error(
        "device {device_id}'s last session ({holder_cmd}) is gone, but it left something a \
         second session would collide with — a recording, or a row this smix cannot read.\n\
         See what it is: smix lease status --device {device_id}\n\
         A recording stops with: smix record stop --device {device_id}"
    )]
    HeldByRemains {
        /// The device.
        device_id: String,
        /// What the dead holder was.
        holder_cmd: String,
    },
    /// The previous holder is gone, but settling what it left behind did
    /// not fully succeed. The device is not handed over in that state —
    /// the next holder would inherit a runner still occupying the
    /// device's automation slot and no way to know.
    #[error("device {device_id} could not be settled after its last holder died:\n{details}")]
    NotSettled {
        /// The device.
        device_id: String,
        /// What settling said, a line for each close; one or more failed.
        details: String,
    },
    /// The ledger itself could not be read or written.
    #[error(transparent)]
    Ledger(#[from] store::LeaseError),
}

mod holder_words;
use holder_words::{idle_clause, mcp_clause, wait_clause};
use smix_lease::holder::caller;

/// A device this process holds the lease on.
///
/// Obtained from [`Leased::acquire`]. Drops the lease's resources on
/// [`Leased::release`].
pub struct Leased<'a> {
    inner: &'a dyn DeviceControl,
    device_id: String,
    /// The machine's ledgers.
    ///
    /// The one `root` this replaces served two jobs — where the ledger
    /// is, and which tree to settle a dead holder's mess in. Only the
    /// first outlives `acquire`; the tree is used there, by the
    /// `CleanupExecutor`, and never again. Keeping it would be keeping
    /// a field for a caller that does not exist.
    lease_dir: LeaseDir,
    /// What settling the previous holder's mess produced, if anything.
    /// Carried so the caller can report it rather than have it vanish
    /// into a log nobody reads.
    settled: Vec<CleanupReport>,
    /// Resource rows that were already in the lease when it was adopted.
    /// Release keeps these: they stand for processes another session
    /// started and this one merely used, and dropping their rows would
    /// erase the ledger's memory of things still running.
    adopted: Adopted,
}

/// What a lease was taken over with: the rows, and the holder that had gone.
#[derive(Debug, Clone, Default)]
pub(crate) struct Adopted {
    rows: Vec<smix_lease::Resource>,
    holder: Option<smix_lease::ProcIdentity>,
}

impl Adopted {
    /// Drop what this process opened. The rows that stay go back to the
    /// holder they were taken from: this process can go on running, and as
    /// their holder it would have everybody else refused.
    pub(crate) fn give_back(
        &self,
        leases: &LeaseDir,
        device_id: &str,
    ) -> Result<(), store::LeaseError> {
        store::drop_process_rows_except(leases, device_id, &self.rows)?;
        let ours = |l: &smix_lease::Lease| l.holder.pid == std::process::id();
        let lease = store::read(leases, device_id)?.filter(ours);
        let (Some(holder), Some(mut lease)) = (&self.holder, lease) else {
            return Ok(());
        };
        lease.holder = holder.clone();
        store::write(leases, &lease)
    }
}

/// Let the device go with everything on it still running, for a holder that
/// goes on running itself. [`Adopted::give_back`] drops the rows its holder
/// opened, a runner among them, and nothing could find that runner again:
/// here every process still there keeps its row.
pub(crate) fn leave_running(
    adopted: &Adopted,
    leases: &LeaseDir,
    device_id: &str,
) -> Result<(), store::LeaseError> {
    let Some(lease) = store::read(leases, device_id)? else {
        return Ok(());
    };
    let nobody = || smix_lease::ProcIdentity {
        // no process, to every reader of a ledger
        pid: 0,
        started_at: String::new(),
        cmd: lease.holder.cmd.clone(),
    };
    let everything = Adopted {
        rows: lease.known_resources().cloned().collect(),
        holder: Some(adopted.holder.clone().unwrap_or_else(nobody)),
    };
    everything.give_back(leases, device_id)
}

impl<'a> Leased<'a> {
    /// Take the device's lease, settling an abandoned session first.
    ///
    /// Three outcomes, and the middle one is the reason this is not just
    /// a boolean: free (granted), in use by someone alive (refused, with
    /// their name), or abandoned (settled by `executor`, *then* granted).
    /// Handing over an abandoned device without settling it first would
    /// give the next holder a device with someone else's runner still on
    /// it.
    pub fn acquire(
        inner: &'a dyn DeviceControl,
        lease_dir: &LeaseDir,
        device_id: &str,
        executor: &dyn CleanupExecutor,
    ) -> Result<Self, AdmissionError> {
        let facts = store::collect_facts(lease_dir, device_id)?;
        let mut adopted = Adopted::default();
        let settled = match smix_lease::assess(&facts) {
            Admission::Granted => Vec::new(),
            Admission::Denied(c) => {
                // "Wait for pid N" is advice about a process, so it may
                // only be given about one that exists. A dead holder's
                // denial is about what it left running — today that is
                // a recording — and the message has to blame the thing
                // that is actually there.
                if !c.holder_alive {
                    return Err(AdmissionError::HeldByRemains {
                        device_id: device_id.to_string(),
                        holder_cmd: c.holder.cmd,
                    });
                }
                return Err(AdmissionError::InUse {
                    device_id: device_id.to_string(),
                    holder_pid: c.holder.pid,
                    holder_cmd: c.holder.cmd,
                    acquired_at: c.acquired_at,
                    idle_secs: facts.existing.as_ref().and_then(|held| {
                        smix_lease::beat::idle_secs(&held.lease.heartbeat_at, &facts.now)
                    }),
                });
            }
            Admission::Adoptable => {
                // The holder is gone and everything it left is a
                // service — most often `runner up`'s own runner, which
                // exists precisely so the next command can drive
                // through it. Take the lease over, resources intact:
                // tearing them down would destroy the thing this
                // command came to use.
                store::set_holder(lease_dir, device_id, store::identify_self())?;
                if let Some(held) = &facts.existing {
                    let services = held.lease.known_resources();
                    adopted = Adopted {
                        rows: services
                            .filter(|r| smix_lease::is_process_backed(r))
                            .cloned()
                            .collect(),
                        holder: Some(held.lease.holder.clone()),
                    };
                }
                Vec::new()
            }
            Admission::Reclaimable { cleanup, .. } => {
                let reports = executor.execute(device_id, &cleanup);
                if reports.iter().any(|r| !r.clean) {
                    // a close that did happen can say what no ledger does any more
                    let said: Vec<&str> = reports.iter().map(|r| r.line.as_str()).collect();
                    return Err(AdmissionError::NotSettled {
                        device_id: device_id.to_string(),
                        details: said.join("\n"),
                    });
                }
                store::remove(lease_dir, device_id)?;
                reports
            }
        };
        Ok(Self {
            inner,
            device_id: device_id.to_string(),
            lease_dir: lease_dir.clone(),
            settled,
            adopted,
        })
    }

    /// What settling the previous holder's session produced. Empty when
    /// the device was already free.
    pub fn settled(&self) -> &[CleanupReport] {
        &self.settled
    }

    /// The device this lease is for.
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// Record something opened on this device, so a later process can
    /// close it if this one dies first.
    pub fn record(&self, resource: smix_lease::Resource) -> Result<(), store::LeaseError> {
        store::add_resource(&self.lease_dir, &self.device_id, resource)
    }

    /// Give the device back.
    ///
    /// Explicit rather than on `Drop`: releasing writes to the ledger and
    /// writing can fail, and a `Drop` that fails has nowhere to say so.
    /// A lease left unreleased is not a leak — the next process finds it,
    /// sees the holder is gone, and settles it. That is the whole design.
    ///
    /// What is dropped is the process-backed rows. A `Booted` row
    /// survives, because it is not part of this lease: it records who may
    /// shut the device down, and the answer does not change just because
    /// one command finished with it. Dropping it here would lose the
    /// right to shut down a device smix itself turned on.
    pub fn release(self) -> Result<(), store::LeaseError> {
        self.adopted.give_back(&self.lease_dir, &self.device_id)
    }

    /// The rows this lease was adopted with — processes another session
    /// started and this one merely used. A caller managing its own
    /// release (the CLI's run lease does) needs the same list, or its
    /// drop erases them.
    #[must_use]
    pub fn inherited(&self) -> &[smix_lease::Resource] {
        &self.adopted.rows
    }

    pub(crate) fn adopted(&self) -> &Adopted {
        &self.adopted
    }

    // === Device level ===

    /// Quieten animations on the device.
    pub async fn set_animations_quiet(&self, quiet: bool) -> Result<(), DeviceControlError> {
        self.inner
            .set_animations_quiet(&self.device_id, quiet)
            .await
    }

    /// Write the device pasteboard.
    pub async fn pasteboard_set(&self, text: &str) -> Result<(), DeviceControlError> {
        self.inner.pasteboard_set(&self.device_id, text).await
    }

    /// Add media to the device library.
    pub async fn add_media(&self, paths: &[String]) -> Result<(), DeviceControlError> {
        self.inner.add_media(&self.device_id, paths).await
    }

    /// Set the simulated location.
    pub async fn location_set(&self, lat: f64, lon: f64) -> Result<(), DeviceControlError> {
        self.inner.location_set(&self.device_id, lat, lon).await
    }

    /// Start a simulated location run.
    pub async fn location_start(
        &self,
        points: &[(f64, f64)],
        speed_mps: Option<f64>,
    ) -> Result<(), DeviceControlError> {
        self.inner
            .location_start(&self.device_id, points, speed_mps)
            .await
    }

    /// Start recording the device display, and write it into the ledger.
    ///
    /// The ledger row is the difference between a recording that survives
    /// this process dying and one that does not. `simctl io recordVideo`
    /// writes its mp4 trailer on SIGINT and on nothing else; a hard kill
    /// of whoever started it leaves an orphan writing into a file that
    /// will never be playable, and — before the row existed — no record
    /// anywhere that it was running.
    ///
    /// A recording that cannot be recorded is stopped again and the error
    /// returned, saying whether the stop worked.
    pub async fn start_recording(&self, output_path: &Path) -> Result<(), DeviceControlError> {
        self.inner
            .start_recording(&self.device_id, output_path)
            .await?;
        let pid = self.inner.recording_pid().await;
        let path = output_path.to_string_lossy().into_owned();
        let recorded = match pid {
            None => Err("its pid is not known".to_string()),
            Some(p) => smix_lease::store::proc_row(p, smix_lease::holder::identify_checked(p)),
        }
        .and_then(|proc| {
            let row = smix_lease::Resource::Recording { path, proc };
            self.record(row).map_err(|e| e.to_string())
        });
        if let Err(why) = recorded {
            let stopped = self
                .inner
                .stop_recording()
                .await
                .map_err(|stop| stop.to_string());
            return Err(DeviceControlError::RecordingNotInLedger { why, pid, stopped });
        }
        Ok(())
    }

    /// Stop the recording and drop its ledger row.
    pub async fn stop_recording(&self) -> Result<(), DeviceControlError> {
        self.inner.stop_recording().await?;
        if let Err(e) = smix_lease::store::drop_resource_kind(
            &self.lease_dir,
            &self.device_id,
            &smix_lease::Resource::Recording {
                path: String::new(),
                proc: smix_lease::store::identify_self(),
            },
        ) {
            // The recording did stop; saying otherwise would have callers
            // retry a stop that already happened.
            eprintln!("warning: recording row not cleared from the device ledger: {e}");
        }
        Ok(())
    }

    // === Destructive level ===

    /// Uninstall the app, taking its container with it.
    pub async fn uninstall(&self, bundle_id: &str) -> Result<(), DeviceControlError> {
        self.inner.uninstall(&self.device_id, bundle_id).await
    }

    /// Reset the device keychain. Device-wide, not app-scoped.
    pub async fn keychain_reset(&self) -> Result<(), DeviceControlError> {
        self.inner.keychain_reset(&self.device_id).await
    }

    /// Reset every privacy grant for the app.
    pub async fn privacy_reset_all(&self, bundle_id: &str) -> Result<(), DeviceControlError> {
        self.inner
            .privacy_reset_all(&self.device_id, bundle_id)
            .await
    }

    /// Wipe the app's persisted data without uninstalling it.
    pub async fn clear_app_sandbox(&self, bundle_id: &str) -> Result<(), DeviceControlError> {
        self.inner
            .clear_app_sandbox(&self.device_id, bundle_id)
            .await
    }

    /// Delete one key from the app's persisted defaults.
    pub async fn user_defaults_delete(
        &self,
        bundle_id: &str,
        key: &str,
    ) -> Result<bool, DeviceControlError> {
        self.inner
            .user_defaults_delete(&self.device_id, bundle_id, key)
            .await
    }

    /// Grant or revoke a permission for the app.
    pub async fn set_permission(
        &self,
        bundle_id: &str,
        permission: Permission,
        action: PermissionAction,
    ) -> Result<(), DeviceControlError> {
        self.inner
            .set_permission(&self.device_id, bundle_id, permission, action)
            .await
    }

    /// Turn the device's screen on. Does not unlock it.
    pub async fn wake(&self) -> Result<(), DeviceControlError> {
        self.inner.wake(&self.device_id).await
    }

    /// Hold the screen on while charging, or stop.
    pub async fn set_stay_awake(&self, on: bool) -> Result<(), DeviceControlError> {
        self.inner.set_stay_awake(&self.device_id, on).await
    }

    /// Lay the device's motion sensor for `orientation` (an emulator).
    pub async fn lay_for_orientation(
        &self,
        orientation: smix_driver::Orientation,
    ) -> Result<(), DeviceControlError> {
        self.inner
            .lay_for_orientation(&self.device_id, orientation)
            .await
    }
}

#[cfg(test)]
mod tests;
