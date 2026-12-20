//! What the host reads after a runner was started, restarted or stopped.

use super::{Object, device};
use crate::outcome::{Verified, changes, fields, looked};
use smix_capsule::runner::HealthRead;
use smix_capsule::runner_state::{Lookup, find};
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use smix_runner_wire::ReadValue;

/// What a port's `/health` puts in a result: `true` for a 200, `false`
/// for a refused connection, nothing for an answer that settles neither.
pub(crate) fn answers(heard: &HealthRead) -> Option<bool> {
    match heard {
        HealthRead::Answers => Some(true),
        HealthRead::Refused => Some(false),
        HealthRead::Inconclusive(_) => None,
    }
}

/// The runner `id`'s ledger records, whether or not the process it names
/// still runs: its port and that process.
pub(crate) fn recorded_runner(
    leases: &LeaseDir,
    id: &str,
) -> Result<Option<(u16, ProcIdentity)>, String> {
    let lease = smix_lease::store::read(leases, id).map_err(|e| e.to_string())?;
    Ok(lease.and_then(|l| {
        l.known_resources().find_map(|r| {
            if let Resource::Runner { port, proc, .. }
            | Resource::AndroidRunner { port, proc, .. } = r
            {
                Some((*port, proc.clone()))
            } else {
                None
            }
        })
    }))
}

/// What the ledger and the port say of a runner brought up on `asked`.
pub(crate) fn serving(
    asked: u16,
    recorded: Result<Option<u16>, String>,
    answers: impl Fn(u16) -> bool,
) -> (Option<Object>, Verified) {
    let port = match recorded {
        Ok(port) => port,
        Err(e) => {
            return (
                None,
                Verified::unread(format!(
                    "the ledger could not be read after the runner came up: {e}"
                )),
            );
        }
    };
    let up = answers(port.unwrap_or(asked));
    let after =
        fields!({ "port": port.unwrap_or(asked), "recorded": port.is_some(), "answers": up });
    let verified = match port {
        None => Verified::differs(
            Cause::Smix,
            ReadValue::of(port.is_some().into()),
            format!(
                "the ledger records no runner for the device after one came up on port {asked}"
            ),
        ),
        Some(port) if port != asked => Verified::differs(
            Cause::Smix,
            ReadValue::of(port.into()),
            format!("the ledger records the runner on port {port}, not on {asked}"),
        ),
        Some(port) if !up => Verified::differs(
            Cause::Host,
            ReadValue::of(up.into()),
            format!("nothing answered /health on port {port} after the runner came up"),
        ),
        Some(port) => Verified::read_as_asked(&(port, up)),
    };
    (Some(after), verified)
}

/// What the ledger and the port say of a runner that was cycled on
/// `asked`. `was` is the process its row named before the cycle. A cycle
/// that started a new process is read from the row naming another one; a
/// restart inside the same process changes nothing the host can read.
pub(crate) fn cycled(
    asked: u16,
    was: Result<Option<ProcIdentity>, String>,
    now: Result<Option<(u16, ProcIdentity)>, String>,
    answers: impl Fn(u16) -> bool,
) -> (Option<Object>, Verified) {
    let process = now.as_ref().ok().cloned().flatten().map(|(_, p)| p);
    let (after, verified) = serving(asked, now.map(|n| n.map(|(port, _)| port)), answers);
    let after = after.map(|mut after| {
        let (pid, started) = match &process {
            Some(p) => (Some(p.pid), Some(p.started_at.as_str())),
            None => (None, None),
        };
        after.insert("pid".into(), pid.into());
        after.insert("startedAt".into(), started.into());
        after
    });
    let verified = match (verified.split(), was, process) {
        (Err(kept), _, _) => kept.into(),
        (Ok(_), Err(e), _) => Verified::unread(format!(
            "the ledger could not be read before the cycle, so the runner there now \
             cannot be told from the one before: {e}"
        )),
        (Ok(_), Ok(None), _) | (Ok(_), Ok(Some(_)), None) => Verified::unread(
            "the ledger recorded no runner process before the cycle to tell the one there now from",
        ),
        (Ok(_), Ok(Some(was)), Some(now))
            if was.pid == now.pid && was.started_at == now.started_at =>
        {
            Verified::unread(format!(
                "the ledger names the same runner process as before the cycle (pid {}, started \
                 {}): the runner was restarted inside it, and neither the ledger nor /health \
                 carries anything such a restart changes, so it could not be told from no restart",
                now.pid, now.started_at
            ))
        }
        (Ok(seen), Ok(Some(_)), Some(_)) => seen.into(),
    };
    (after, verified)
}

/// What the ledger and the port say of a runner that was stopped. `port`
/// is where it answered before, when anything said.
pub(crate) fn stopped(
    port: Option<u16>,
    recorded: Result<Option<u16>, String>,
    health: impl Fn(u16) -> HealthRead,
) -> (Option<Object>, Verified) {
    let row = match recorded {
        Ok(row) => row,
        Err(e) => {
            return (
                None,
                Verified::unread(format!(
                    "the ledger could not be read after the runner was stopped: {e}"
                )),
            );
        }
    };
    let heard = port.map(|port| (port, health(port)));
    let up = heard.as_ref().and_then(|(_, heard)| answers(heard));
    let after = fields!({ "port": port, "recorded": row.is_some(), "answers": up });
    let verified = match (row, heard) {
        (Some(still), _) => Verified::differs(
            Cause::Smix,
            ReadValue::of(row.is_some().into()),
            format!("the ledger still records a runner on port {still} after it was stopped"),
        ),
        (None, Some((port, HealthRead::Answers))) => Verified::differs(
            Cause::Host,
            ReadValue::of(true.into()),
            format!("something still answers /health on port {port} after the runner was stopped"),
        ),
        (None, Some((port, HealthRead::Inconclusive(why)))) => Verified::unread(format!(
            "whether anything still listens on port {port} could not be told: {why}"
        )),
        (None, heard @ (Some((_, HealthRead::Refused)) | None)) => Verified::read_as_asked(&heard),
    };
    (Some(after), verified)
}

/// [`stopped`] for an Android runner, with what the device said of the
/// runner's process: the host's port refuses once the forward is gone,
/// whether or not the process it led to still runs. `running` is the last
/// look at that process and the one before it.
pub(crate) fn stopped_on_android(
    serial: &str,
    host_side: (Option<Object>, Verified),
    running: Result<(bool, Option<bool>), String>,
) -> (Option<Object>, Verified) {
    let (mut after, verified) = match host_side {
        (Some(after), verified) => (after, verified),
        (None, verified) => return (None, verified),
    };
    after.insert(
        "running".into(),
        running.as_ref().ok().map(|(now, _)| *now).into(),
    );
    let verified = match (verified.split(), running) {
        (Err(kept), _) => kept.into(),
        (Ok(_), Err(e)) => Verified::unread(format!(
            "whether the runner's process still runs on {serial} could not be read: {e}"
        )),
        (Ok(_), Ok((now @ true, previous))) => Unverified::at_the_deadline(
            (&now, previous.as_ref()),
            Cause::Device,
            |now| ReadValue::flag(*now),
            |_| {
                looked::for_the_bound(format_args!(
                    "the runner's process is still running on {serial} after it was stopped,"
                ))
            },
            |a, b| a == b,
        )
        .into(),
        (Ok(seen), Ok((false, _))) => seen.into(),
    };
    (Some(after), verified)
}

fn leases() -> Result<LeaseDir, String> {
    smix_capsule::runner::machine_leases()
}

/// The runner row for `id`, or with no device the one on `port`: the
/// device it is recorded for, its port and the process it names.
fn row(id: Option<&str>, port: Option<u16>) -> Result<Option<(String, u16, ProcIdentity)>, String> {
    let leases = leases()?;
    let id = match (id, port) {
        (Some(id), _) => id.to_string(),
        (None, Some(port)) => match find(&leases, Lookup::Port(port))? {
            Some(st) => st.udid,
            None => return Ok(None),
        },
        (None, None) => return Ok(None),
    };
    Ok(recorded_runner(&leases, &id)?.map(|(port, proc)| (id, port, proc)))
}

/// `runner up` brought a runner up for `id` on `port`.
pub(crate) fn runner_up(id: &str, port: u16) -> crate::outcome::Outcome {
    let recorded = row(Some(id), None).map(|r| r.map(|(_, port, _)| port));
    let (after, verified) = serving(port, recorded, smix_capsule::runner::health_ok);
    changes::RUNNER_UP
        .done(device(id), verified)
        .after_read(after.as_ref())
}

/// The runner `runner cycle` is about to restart on `port`, `id`'s when
/// one was named: the process its row names, read before the cycle.
pub(crate) struct Cycle {
    id: Option<String>,
    port: u16,
    was: Result<Option<ProcIdentity>, String>,
}

impl Cycle {
    pub(crate) fn before(id: Option<&str>, port: u16) -> Self {
        Self {
            id: id.map(str::to_string),
            port,
            was: row(id, Some(port)).map(|r| r.map(|(_, _, proc)| proc)),
        }
    }

    /// `runner cycle` restarted it.
    pub(crate) fn done(self) {
        let recorded = row(self.id.as_deref(), Some(self.port));
        let on = match (&recorded, &self.id) {
            (_, Some(id)) => device(id),
            (Ok(Some((id, _, _))), None) => device(id),
            (Ok(None) | Err(_), None) => None,
        };
        let before = match &self.was {
            Ok(Some(was)) => Some(fields!({ "pid": was.pid, "startedAt": was.started_at })),
            Ok(None) | Err(_) => None,
        };
        let now = recorded.map(|r| r.map(|(_, port, proc)| (port, proc)));
        let (after, verified) = cycled(self.port, self.was, now, smix_capsule::runner::health_ok);
        let result = changes::RUNNER_CYCLE.done(on, verified);
        let result = match before {
            Some(before) => result.before(&before),
            None => result,
        };
        result.after_read(after.as_ref()).print();
    }
}

/// A stop is not read back when the ledger could not say, before it, what
/// there was to look for afterwards.
fn known_before(unread: Option<&str>, verified: Verified) -> Verified {
    match (verified, unread) {
        (Verified::Matched(_), Some(e)) => Verified::unread(format!(
            "the ledger could not be read before the runner was stopped, so the port it \
             recorded was never asked: {e}"
        )),
        (verified, Some(_) | None) => verified,
    }
}

mod by_device;
mod down;
pub(crate) use by_device::forward_still_recorded;
pub(crate) use down::Runner;

#[cfg(test)]
mod tests;
