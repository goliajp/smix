//! What a teardown was asked to stop, and the ledger rows it starts from.

use super::*;
use crate::holder_gate::{ios_forward_holder, ios_forward_of, ios_recorded_for};
use crate::runner_rows::{Beside, another_process, live_on_port_except, pid_and_start};
use crate::shutdown_gate::StoppedByMe;
use smix_lease::store::LeaseDir;

/// How a teardown's caller named the runner.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Named<'a> {
    /// The runner on this port, whichever device the ledgers say it drives.
    Port(u16),
    /// The runner this device's own ledger records.
    Device(&'a str),
    /// That runner, as long as it is still this process.
    Launcher {
        udid: &'a str,
        launcher: &'a ProcIdentity,
    },
    /// What answers on the port, for a device whose ledger has no row there.
    /// Another device's row on that port, of a live process or a dead one,
    /// is not this teardown's.
    Unrecorded { udid: &'a str, port: u16 },
}

/// What a teardown ended, and whether its port was asked afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    port: u16,
    /// The recorded runner that was interrupted: its pid and start time.
    pub(crate) runner: Option<(u32, i64)>,
    /// Who else the ledgers record on the port, when that is why it was not
    /// asked.
    pub(crate) beside: Option<Beside>,
    /// The device that was named, when its ledger had no row to stop.
    unrecorded: Option<String>,
}

impl Stopped {
    pub(super) fn on(port: u16, runner: Option<(u32, i64)>) -> Self {
        Stopped {
            port,
            runner,
            beside: None,
            unrecorded: None,
        }
    }

    /// Why the port was not asked whether it closed; `None` when it was.
    #[must_use]
    pub fn port_not_asked(&self) -> Option<String> {
        let why = self.beside.as_ref()?.not_asked(self.port);
        Some(match &self.unrecorded {
            Some(udid) => {
                format!("{why}; no runner was recorded for {udid}, so none was stopped")
            }
            None => why,
        })
    }

    /// The runner this ended, for a shutdown's question whether a session
    /// still drives the device.
    #[must_use]
    pub fn by_me(&self) -> StoppedByMe {
        let mut stopped = StoppedByMe::default();
        if let Some((pid, started)) = self.runner {
            stopped.record(self.port, pid, started);
        }
        stopped
    }
}

pub(super) struct Rows {
    pub(super) port: u16,
    pub(super) recorded: Option<RecordedRunner>,
    /// The forwards recorded with no runner; not read when there is one.
    pub(super) forwards: Vec<ForwardEntry>,
}

/// The rows of what was named. `guarded` is a caller that answers for each
/// device itself; without one, every forward's holder is asked here, before
/// any of them is stopped.
pub(super) fn rows_of(
    leases: &LeaseDir,
    named: Named<'_>,
    take_over: bool,
    guarded: bool,
) -> Result<Rows, DownError> {
    let udid = match named {
        Named::Port(port) => {
            let recorded = ios_recorded_on(leases, port)?;
            let forwards = match (&recorded, guarded) {
                (Some(_), _) => Vec::new(),
                (None, true) => ios_forwards_on(leases, port)?,
                (None, false) => ios_forward_entries_gate(leases, port, take_over)?,
            };
            return Ok(Rows {
                port,
                recorded,
                forwards,
            });
        }
        Named::Unrecorded { udid, port } => {
            let on = live_on_port_except(leases, port, udid);
            if let (None, Some(unread)) = (on.row(), on.first()) {
                return Err(DownError::refused(Some(udid), unread.not_asked(port)));
            }
            return Ok(Rows {
                port,
                recorded: None,
                forwards: Vec::new(),
            });
        }
        Named::Device(udid) | Named::Launcher { udid, .. } => udid,
    };
    if let Some(recorded) = ios_recorded_for(leases, udid)? {
        if let Named::Launcher { launcher, .. } = named
            && another_process(launcher, &recorded.proc)
        {
            let why = replaced(udid, launcher, &recorded.proc);
            return Err(DownError::refused(Some(udid), why));
        }
        return Ok(Rows {
            port: recorded.state.port,
            recorded: Some(recorded),
            forwards: Vec::new(),
        });
    }
    // a forward with no runner can be another bring-up's, still on its way
    let (what, forward) = if matches!(named, Named::Launcher { .. }) {
        ("a runner", None)
    } else {
        ("a runner or a port forward", ios_forward_of(leases, udid)?)
    };
    let Some((port, forward)) = forward else {
        return Err(DownError::refused(
            Some(udid),
            format!(
                "the ledger no longer records {what} for {udid} — nothing \
                 was stopped. `smix status` shows which runners are up."
            ),
        ));
    };
    if !guarded {
        ios_forward_holder(leases, port, udid, take_over)?;
    }
    Ok(Rows {
        port,
        recorded: None,
        forwards: vec![forward],
    })
}

/// The refusal to stop `meant` where `udid`'s ledger names `recorded`.
pub(super) fn replaced(udid: &str, meant: &ProcIdentity, recorded: &ProcIdentity) -> String {
    format!(
        "the runner recorded for {udid} is another process by now ({}) than the one this \
         teardown is about ({}), so it was left as it is. `smix runner cycle --device {udid}` \
         restarts the one there now, and `smix runner down --device {udid}` stops it, unless \
         another run holds it.",
        pid_and_start(recorded),
        pid_and_start(meant)
    )
}

/// The other device on the port of a teardown that named its own. The port
/// cannot say then whether this one closed, and what answers there is not
/// this teardown's to ask or end.
pub(super) fn beside(leases: &LeaseDir, named: Named<'_>, port: u16) -> Option<Beside> {
    match named {
        Named::Port(_) => None,
        Named::Device(udid) | Named::Launcher { udid, .. } | Named::Unrecorded { udid, .. } => {
            live_on_port_except(leases, port, udid).first()
        }
    }
}

/// [`down`] for the runner `udid`'s own ledger records, whatever else is
/// recorded on its port.
pub fn down_device(udid: &str, include_unrecorded: bool, take_over: bool) -> Result<(), DownError> {
    down_with(Named::Device(udid), include_unrecorded, take_over)
}

/// What answers on `port`, ended for a person who named `udid`, which has no
/// row in any ledger, and said that an unrecorded runner may be ended. No
/// other device's row is removed, also one whose process is gone, and nothing
/// is ended while another's row on the port is running or cannot be asked.
pub fn down_unrecorded(udid: &str, port: u16) -> Result<(), DownError> {
    let leases = machine_leases().map_err(|why| DownError::refused(None, why))?;
    down_unrecorded_asking(&leases, udid, port, &mut PortProbes::live(&mut signal))
}

pub(super) fn down_unrecorded_asking(
    leases: &LeaseDir,
    udid: &str,
    port: u16,
    probes: &mut PortProbes<'_>,
) -> Result<(), DownError> {
    let PortProbes {
        survey,
        health_ok,
        read_health,
        signal,
    } = probes;
    // a runner can come up and be recorded while the port is asked, the named
    // device's own too, and the survey then finds that one
    let recorded_since = || {
        let on = live_on_port_except(leases, port, "").first()?;
        Some(format!("port {port}: {}", on.beside_a_close()))
    };
    let mut unless_recorded = |pid: u32, sig: &str| match recorded_since() {
        Some(why) => Err(why),
        None => signal(pid, sig),
    };
    let mut probes = PortProbes {
        survey: *survey,
        health_ok: *health_ok,
        read_health: *read_health,
        signal: &mut unless_recorded,
    };
    let named = Named::Unrecorded { udid, port };
    let ended = down_impl(leases, named, true, false, None, &mut probes)?;
    match ended.port_not_asked().or_else(recorded_since) {
        Some(why) => Err(DownError::refused(Some(udid), why)),
        None => Ok(()),
    }
}

/// The teardown of a caller that was given a device and a port together
/// long before, a capsule's record or a bound session: the device's own rows
/// where it has any. With none, the port is asked whether a runner answers
/// there, unless it is another device's by now, and no other device's row is
/// removed.
pub fn down_bound(leases: &LeaseDir, udid: &str, port: u16) -> Result<Stopped, DownError> {
    let has_row =
        ios_recorded_for(leases, udid)?.is_some() || ios_forward_of(leases, udid)?.is_some();
    let named = if has_row {
        Named::Device(udid)
    } else if let Some(other) = live_on_port_except(leases, port, udid).row() {
        let mut nothing = Stopped::on(port, None);
        nothing.beside = Some(Beside::Row(other.clone()));
        nothing.unrecorded = Some(udid.to_string());
        if let Some(why) = nothing.port_not_asked() {
            println!("runner down: {why}");
        }
        return Ok(nothing);
    } else {
        Named::Unrecorded { udid, port }
    };
    let mut send = signal;
    let mut probes = PortProbes::live(&mut send);
    down_impl(leases, named, false, false, None, &mut probes)
}
