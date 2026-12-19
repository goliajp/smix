//! The one question asked before a runner is ended: whose run is on this
//! device, and could that be read at all.
//!
//! Android `runner up` / `runner down` and iOS `runner down` each used to
//! carry their own copy of it, and each copy read "could not read the
//! ledger" as "nobody holds it". `--take-over` was checked before the
//! read, so with it nothing was read at all.

use smix_lease::ProcIdentity;
use smix_lease::holder::{self, Refusal};
use smix_lease::store::LeaseDir;

use crate::runner::RunnerState;
use crate::runner_rows::ForwardEntry;
use crate::runner_state::{self, Lookup, RecordedRunner};

/// Why a teardown did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownError {
    /// Stopped: somebody else's run is on the device, or whose it is could
    /// not be read. Whoever reads it does nothing more against that device;
    /// what this teardown had already ended or failed to end goes before the
    /// refusal in `why`.
    Refused {
        /// The device the refusal is about, or `None` when none can be
        /// named, as when the machine's ledgers cannot be read: then no
        /// device may be taken for safe.
        device: Option<String>,
        /// What was refused and why.
        why: String,
    },
    /// Something was attempted and did not finish.
    Failed(String),
}

impl std::fmt::Display for DownError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DownError::Refused { why: s, .. } | DownError::Failed(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for DownError {}

impl DownError {
    /// A refusal about `device`.
    pub fn refused(device: Option<&str>, why: impl Into<String>) -> Self {
        DownError::Refused {
            device: device.map(str::to_string),
            why: why.into(),
        }
    }

    /// The same answer, with the `problems` a teardown met before it first.
    pub(crate) fn after(self, problems: &[String]) -> Self {
        if problems.is_empty() {
            return self;
        }
        let first = problems.join("\n");
        match self {
            DownError::Refused { device, why } => DownError::Refused {
                device,
                why: format!("{first}\n{why}"),
            },
            DownError::Failed(why) => DownError::Failed(format!("{first}\n{why}")),
        }
    }
}

impl From<DownError> for String {
    fn from(e: DownError) -> Self {
        e.to_string()
    }
}

impl From<String> for DownError {
    fn from(s: String) -> Self {
        DownError::Failed(s)
    }
}

/// May `runner {verb}` end the runner on Android device `serial`?
pub fn android_gate(
    leases: &LeaseDir,
    serial: &str,
    take_over: bool,
    verb: &str,
) -> Result<(), DownError> {
    holder::may_end(holder::foreign_holder(leases, serial), take_over).map_err(|r| match r {
        Refusal::Foreign(h) => DownError::refused(Some(serial), android_refusal(serial, &h, verb)),
        Refusal::Unreadable(u) => {
            DownError::refused(Some(serial), u.refusal(&format!("`runner {verb}`")))
        }
    })
}

/// May `runner down` end the runner recorded on `port`? The runner it
/// found, read once, for the teardown that follows.
pub fn ios_gate(
    leases: &LeaseDir,
    port: u16,
    take_over: bool,
) -> Result<Option<RunnerState>, DownError> {
    let Some(st) = ios_recorded_on(leases, port)? else {
        return Ok(None);
    };
    ios_runner_holder(leases, port, &st.state.udid, take_over)?;
    Ok(Some(st.state))
}

pub(crate) fn ios_recorded_on(
    leases: &LeaseDir,
    port: u16,
) -> Result<Option<RecordedRunner>, DownError> {
    runner_state::find_recorded(leases, Lookup::Port(port)).map_err(|why| {
        DownError::refused(
            None,
            unreadable_port(leases, port, why).refusal("`runner down`"),
        )
    })
}

/// The runner `udid`'s own ledger records. One that does not read is refused
/// with that file named, whatever another device's holds.
pub(crate) fn ios_recorded_for(
    leases: &LeaseDir,
    udid: &str,
) -> Result<Option<RecordedRunner>, DownError> {
    runner_state::find_recorded(leases, Lookup::Device(udid))
        .map_err(|why| unreadable_device(leases, udid, why))
}

/// The port forward `udid`'s own ledger records, and the port it is on.
pub(crate) fn ios_forward_of(
    leases: &LeaseDir,
    udid: &str,
) -> Result<Option<(u16, ForwardEntry)>, DownError> {
    let entry = crate::runner_rows::forward_entry_of(leases, udid)
        .map_err(|why| unreadable_device(leases, udid, why))?;
    Ok(entry.and_then(|entry| match entry.row {
        smix_lease::Resource::PortForward { local_port, .. } => Some((local_port, entry)),
        _ => None,
    }))
}

fn unreadable_device(leases: &LeaseDir, udid: &str, why: String) -> DownError {
    let unreadable = holder::HolderUnreadable {
        device: udid.to_string(),
        why,
        ledger: Some(leases.path().join(format!("{udid}.json"))),
        pid: None,
    };
    DownError::refused(Some(udid), unreadable.refusal("`runner down`"))
}

pub(crate) fn ios_runner_holder(
    leases: &LeaseDir,
    port: u16,
    udid: &str,
    take_over: bool,
) -> Result<(), DownError> {
    holder::may_end(holder::foreign_holder(leases, udid), take_over).map_err(|r| match r {
        Refusal::Foreign(h) => DownError::refused(Some(udid), ios_refusal(port, &h)),
        Refusal::Unreadable(u) => DownError::refused(Some(udid), u.refusal("`runner down`")),
    })
}

/// May `runner down` stop the port forward recorded on `port`, when no
/// runner is recorded there? The devices it is recorded for.
///
/// A bring-up on a phone records its forwarder before the runner exists,
/// so a forward with no runner is either one a failed bring-up left or
/// one a bring-up in progress is about to use. The holder says which.
pub fn ios_forward_gate(
    leases: &LeaseDir,
    port: u16,
    take_over: bool,
) -> Result<Vec<String>, DownError> {
    Ok(ios_forward_entries_gate(leases, port, take_over)?
        .into_iter()
        .map(|entry| entry.udid)
        .collect())
}

/// Ledger devices with an iOS forward on this local port.
#[doc(hidden)]
pub fn ios_forward_devices(leases: &LeaseDir, port: u16) -> Result<Vec<String>, DownError> {
    Ok(ios_forwards_on(leases, port)?
        .into_iter()
        .map(|entry| entry.udid)
        .collect())
}

pub(crate) fn ios_forward_entries_gate(
    leases: &LeaseDir,
    port: u16,
    take_over: bool,
) -> Result<Vec<ForwardEntry>, DownError> {
    let entries = ios_forwards_on(leases, port)?;
    for entry in &entries {
        ios_forward_holder(leases, port, &entry.udid, take_over)?;
    }
    Ok(entries)
}

pub(crate) fn ios_forwards_on(
    leases: &LeaseDir,
    port: u16,
) -> Result<Vec<ForwardEntry>, DownError> {
    crate::runner_rows::forward_entries_on(leases, port).map_err(|why| {
        DownError::refused(
            None,
            unreadable_port(leases, port, why).refusal("`runner down`"),
        )
    })
}

pub(crate) fn ios_forward_holder(
    leases: &LeaseDir,
    port: u16,
    udid: &str,
    take_over: bool,
) -> Result<(), DownError> {
    holder::may_end(holder::foreign_holder(leases, udid), take_over).map_err(|r| match r {
        Refusal::Foreign(h) => DownError::refused(Some(udid), ios_forward_refusal(port, udid, &h)),
        Refusal::Unreadable(u) => DownError::refused(Some(udid), u.refusal("`runner down`")),
    })
}

/// The refusal `runner down` gives for a port forward on a device
/// somebody else is driving.
pub fn ios_forward_refusal(port: u16, udid: &str, holder: &ProcIdentity) -> String {
    format!(
        "the port forward on port {port} leads to {udid}, a device another process is \
         driving, so `runner down` would end a run that is not ours.\n\n  pid {}: {}\n\n\
         Wait for it to finish, or say `--take-over` to stop it deliberately.",
        holder.pid, holder.cmd,
    )
}

/// Which device is behind `port` could not be read. The ledger that
/// failed is named when one does, so the refusal can say which file to
/// look at.
fn unreadable_port(leases: &LeaseDir, port: u16, mut why: String) -> holder::HolderUnreadable {
    let broken = match leases.device_ids() {
        Ok(ids) => ids
            .into_iter()
            .find(|id| smix_lease::store::read(leases, id).is_err()),
        Err(e) if why.contains(&e.to_string()) => None,
        Err(e) => {
            why = format!("{why}; {e}");
            None
        }
    };
    holder::HolderUnreadable {
        device: format!(
            "the device behind port {port}{}",
            broken
                .as_ref()
                .map(|id| format!(" (ledger {id})"))
                .unwrap_or_default()
        ),
        why,
        ledger: broken.and_then(|id| smix_lease::store::lease_path(leases, &id).ok()),
        pid: None,
    }
}

/// The refusal text, in one place so `up` and `down` say the same thing.
pub fn android_refusal(serial: &str, holder: &ProcIdentity, verb: &str) -> String {
    format!(
        "{serial} is being driven by another process, so `runner {verb}` would \
         end a run that is not ours.\n\n  pid {}: {}\n\n\
         An Android device has one runner -- one instrumentation package, one \
         device-side port -- so there is no version of this that touches only \
         ours. Wait for it, or say `--take-over` to replace it deliberately.",
        holder.pid, holder.cmd,
    )
}

/// The refusal `runner down` gives for a runner somebody else is driving.
pub fn ios_refusal(port: u16, holder: &ProcIdentity) -> String {
    format!(
        "the runner on port {port} is on a device another process is driving, so \
         `runner down` would end a run that is not ours.\n\n  pid {}: {}\n\n\
         Wait for it to finish, or say `--take-over` to stop it deliberately.",
        holder.pid, holder.cmd,
    )
}
