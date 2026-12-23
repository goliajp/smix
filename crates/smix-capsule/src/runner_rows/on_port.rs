//! What other devices' ledgers record on a port a command is about.
//!
//! One port is held by one process, and the ledgers are one file per device,
//! so two of them can name the same port. A command that knows its device
//! asks here whether the port can speak for it.

use smix_lease::Resource;
use smix_lease::holder::probe_checked;
use smix_lease::store::{self, LeaseDir};

mod said;

/// The kinds of row that claim a port of this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// A runner.
    Runner,
    /// The forward that leads to a phone's runner.
    PortForward,
}

impl std::fmt::Display for RowKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RowKind::Runner => "runner",
            RowKind::PortForward => "port forward",
        })
    }
}

/// Another device's row on the port, whose process has not been seen to end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherRow {
    /// The device it is recorded for.
    pub device: String,
    /// What it records.
    pub what: RowKind,
    /// The process it names.
    pub pid: u32,
    /// Why the process could not be asked whether it runs; `None` when it
    /// runs.
    pub unasked: Option<String>,
}

/// A ledger that did not read, so what it records on the port is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadLedger {
    /// The device; `None` when the ledgers could not be listed at all.
    pub device: Option<String>,
    /// Why it did not read.
    pub why: String,
}

/// What the ledgers of the other devices say of one port.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OnPort {
    /// Rows whose process runs.
    pub live: Vec<OtherRow>,
    /// Rows whose process could not be asked.
    pub unprobed: Vec<OtherRow>,
    /// Ledgers that did not read.
    pub unread: Vec<UnreadLedger>,
}

/// The one thing a command names when the port cannot speak for its device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Beside {
    /// A row of another device.
    Row(OtherRow),
    /// A ledger that may hold one.
    Unread(UnreadLedger),
}

impl OnPort {
    /// The first row on the port: one that runs before one not asked.
    #[must_use]
    pub fn row(&self) -> Option<&OtherRow> {
        self.live.first().or_else(|| self.unprobed.first())
    }

    /// The first row, else the first ledger that did not read.
    #[must_use]
    pub fn first(&self) -> Option<Beside> {
        self.row()
            .cloned()
            .map(Beside::Row)
            .or_else(|| self.unread.first().cloned().map(Beside::Unread))
    }
}

/// The runner and port forward rows on `port` of every device but `udid`,
/// left out when their process is gone or its pid was reused. An Android
/// runner's is none of them: see [`any_live_on_port_except`].
#[must_use]
pub fn live_on_port_except(leases: &LeaseDir, port: u16, udid: &str) -> OnPort {
    on_port(leases, port, udid, false)
}

/// [`live_on_port_except`], Android runners included: adb gives a host port
/// to one device at a time, so another one's runner on it is what answers.
#[must_use]
pub fn any_live_on_port_except(leases: &LeaseDir, port: u16, udid: &str) -> OnPort {
    on_port(leases, port, udid, true)
}

fn on_port(leases: &LeaseDir, port: u16, udid: &str, android: bool) -> OnPort {
    let mut on = OnPort::default();
    let ids = match leases.device_ids() {
        Ok(ids) => ids,
        Err(e) => {
            on.unread.push(UnreadLedger {
                device: None,
                why: e.to_string(),
            });
            return on;
        }
    };
    for id in ids {
        if id.eq_ignore_ascii_case(udid) {
            continue;
        }
        let lease = match store::read(leases, &id) {
            Ok(Some(lease)) => lease,
            Ok(None) => continue,
            Err(e) => {
                on.unread.push(UnreadLedger {
                    device: Some(id),
                    why: e.to_string(),
                });
                continue;
            }
        };
        for row in lease.known_resources() {
            let (what, at, proc) = match row {
                Resource::Runner { port, proc, .. } => (RowKind::Runner, port, proc),
                Resource::AndroidRunner { port, proc, .. } if android => {
                    (RowKind::Runner, port, proc)
                }
                Resource::PortForward {
                    local_port, proc, ..
                } => (RowKind::PortForward, local_port, proc),
                _ => continue,
            };
            if *at != port {
                continue;
            }
            let other = |unasked| OtherRow {
                device: id.clone(),
                what,
                pid: proc.pid,
                unasked,
            };
            match probe_checked(proc) {
                Ok(probe) if probe.pid_exists && probe.identity_matches => {
                    on.live.push(other(None));
                }
                Ok(_) => {}
                Err(e) => on.unprobed.push(other(Some(e.to_string()))),
            }
        }
    }
    on
}

/// Whether `udid`'s ledger records a runner whose process runs.
fn own_runner_runs(leases: &LeaseDir, udid: &str) -> bool {
    use crate::runner_state::{Lookup, find_recorded};
    find_recorded(leases, Lookup::Device(udid)).is_ok_and(|recorded| {
        recorded.is_some_and(|r| {
            probe_checked(&r.proc).is_ok_and(|probe| probe.pid_exists && probe.identity_matches)
        })
    })
}

/// The second look of a bring-up, once `child`, its own `what`, is in
/// `udid`'s ledger: each of two bring-ups writes its row before it looks
/// again, so at least one of them sees the other. When another device is on
/// the port, `child` is ended, `take_back` drops its row, and the sentence
/// says whose port it is.
pub(crate) fn gives_way(
    leases: &LeaseDir,
    port: u16,
    udid: &str,
    what: RowKind,
    child: &mut std::process::Child,
    take_back: impl FnOnce() -> Result<(), String>,
) -> Option<String> {
    let on = live_on_port_except(leases, port, udid);
    let other = on.row()?;
    let own = child.id();
    let taken_back = super::end_started(child)
        .map_err(|e| format!("was not taken back: {e}; its row is kept"))
        .and_then(|()| {
            take_back().map_err(|e| {
                format!("was stopped again, but its record was not all taken back: {e}")
            })
        });
    Some(other.taken_while_starting(port, what, udid, own, taken_back))
}

#[cfg(test)]
mod tests;
