//! What the host reads after a runner was started, restarted or stopped.

use super::{Object, device};
use crate::outcome::{Verified, changes, fields, looked};
use smix_capsule::runner::{HealthDetail, HealthRead, SOFT_CYCLE_GRACE};
use smix_capsule::runner_state::{Lookup, find};
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use smix_runner_wire::ReadValue;
use std::convert::Infallible;
use std::time::Duration;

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

/// How long a cycled runner's port is looked at for another start. A
/// restart in place closes the port a moment after the cycle was answered
/// and opens it when the grace is over, so the looking covers the grace and
/// then as long as any other change is given.
const CYCLE_BOUND: Duration =
    Duration::from_secs(SOFT_CYCLE_GRACE.as_secs() + looked::BOUND.as_secs());

/// What a port's `/health` said of when the service behind it started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    /// The port gave no 200.
    Silent,
    /// A 200 whose body did not arrive whole.
    CutShort,
    /// A 200 that does not say.
    Unsaid,
    /// In milliseconds since the epoch.
    At(u64),
}

impl Start {
    fn read(port: u16) -> Self {
        match smix_capsule::runner::health_detail(port) {
            HealthDetail::NoAnswer => Self::Silent,
            HealthDetail::CutShort => Self::CutShort,
            HealthDetail::Said(health) => health.started_at_ms.map_or(Self::Unsaid, Self::At),
        }
    }

    fn ms(self) -> Option<u64> {
        match self {
            Self::Silent | Self::CutShort | Self::Unsaid => None,
            Self::At(ms) => Some(ms),
        }
    }

    /// Whether another look can still read something else after a cycle of
    /// the runner that said `before`.
    fn may_still_change(self, before: Self) -> bool {
        match self {
            Self::Silent | Self::CutShort => true,
            Self::Unsaid => false,
            Self::At(_) => self == before,
        }
    }

    /// What `look` says of a runner that was cycled after it said `before`,
    /// looked at until it can say nothing else or [`CYCLE_BOUND`] has passed.
    async fn after_a_cycle(before: Self, look: impl Fn() -> Self) -> looked::Looked<Self> {
        let look = || std::future::ready(Ok::<_, Infallible>(look()));
        let Ok(looked) =
            looked::until_for(CYCLE_BOUND, look, |start| !start.may_still_change(before)).await;
        looked
    }
}

/// Whether two rows name one process: a pid handed out again to a process
/// started later is another one.
fn same_process(was: &ProcIdentity, now: &ProcIdentity) -> bool {
    was.pid == now.pid && was.started_at == now.started_at
}

/// What is said of a cycled runner whose port was silent until the looking
/// ended, when that does not say its service failed. The port is closed
/// while a restart in place waits for the requests it is still answering,
/// which can be longer than the grace, so only a process that has ended, or
/// another one that did not come up, has failed.
fn not_back(
    port: u16,
    was: &Result<Option<ProcIdentity>, String>,
    before: Start,
    now: &ProcIdentity,
    runs: Result<bool, String>,
) -> Option<Verified> {
    let bound = CYCLE_BOUND.as_secs();
    let answered = if before == Start::Silent {
        ""
    } else {
        " answered /health before the cycle and"
    };
    let pid = now.pid;
    match (was, runs) {
        (_, Ok(false)) => None,
        (Err(e), Ok(true) | Err(_)) => Some(Verified::unread(format!(
            "nothing answered /health on port {port} within the {bound} s bound, and the ledger \
             could not be read before the cycle, so whether the runner is the one from before, \
             still restarting, cannot be told: {e}"
        ))),
        (Ok(Some(was)), Ok(true)) if same_process(was, now) => Some(Verified::unread(format!(
            "the runner on port {port}{answered} had not come back within the {bound} s bound, \
             and its process (pid {pid}) still runs: it may still be restarting"
        ))),
        (Ok(Some(was)), Err(e)) if same_process(was, now) => Some(Verified::unread(format!(
            "the runner on port {port}{answered} had not come back within the {bound} s bound, \
             and whether its process (pid {pid}) still runs could not be read: {e}"
        ))),
        (Ok(Some(_) | None), Ok(true) | Err(_)) => None,
    }
}

/// What the ledger and the port say of a runner that was cycled on
/// `asked`. `was` is the process its row named before the cycle and
/// `before` what its port said then. A service that started again says
/// another start, whether or not its process is the same one; where the
/// port did not say, only a row naming another process tells a cycle.
/// `runs` says whether a process is there; it is asked only about a runner
/// that was silent when the looking ended.
pub(crate) fn cycled(
    asked: u16,
    was: Result<Option<ProcIdentity>, String>,
    before: Start,
    now: Result<Option<(u16, ProcIdentity)>, String>,
    looked: looked::Looked<Start>,
    runs: impl Fn(&ProcIdentity) -> Result<bool, String>,
) -> (Option<Object>, Verified) {
    let start = looked.read;
    let process = now.as_ref().ok().cloned().flatten().map(|(_, p)| p);
    let port = now
        .as_ref()
        .ok()
        .and_then(Option::as_ref)
        .map_or(asked, |(port, _)| *port);
    let recorded = now.map(|n| n.map(|(port, _)| port));
    let (after, verified) = serving(asked, recorded, |_| start != Start::Silent);
    let after = after.map(|mut after| {
        let (pid, started) = match &process {
            Some(p) => (Some(p.pid), Some(p.started_at.as_str())),
            None => (None, None),
        };
        after.insert("pid".into(), pid.into());
        after.insert("startedAt".into(), started.into());
        after.insert("startedAtMs".into(), start.ms().into());
        after
    });
    let another = |was: &ProcIdentity| process.as_ref().is_some_and(|now| !same_process(was, now));
    let not_back = match &process {
        Some(now) if start == Start::Silent && port == asked => {
            not_back(port, &was, before, now, runs(now))
        }
        Some(_) | None => None,
    };
    let verified = match (verified.split(), before, start) {
        (Err(kept), _, _) => not_back.unwrap_or_else(|| kept.into()),
        (Ok(_), Start::At(was), Start::At(now)) if was == now => Verified::differs(
            Cause::Host,
            ReadValue::of(now.into()),
            format!(
                "the runner on port {port} answers with the same start ({now}) as before the \
                 cycle: its service was not restarted"
            ),
        ),
        (Ok(seen), Start::At(_), Start::At(_)) => seen.into(),
        (Ok(seen), _, _) => match (was, before, start) {
            (Ok(Some(was)), _, _) if another(&was) => seen.into(),
            (Err(e), _, _) => Verified::unread(format!(
                "the ledger could not be read before the cycle, so the runner there now \
                 cannot be told from the one before: {e}"
            )),
            (Ok(_), Start::CutShort, _) | (Ok(_), _, Start::CutShort) => Verified::unread(format!(
                "an answer of /health on port {port} was cut short, so when the runner's service \
                 started could not be read both before and after the cycle"
            )),
            (Ok(_), Start::Silent, Start::At(_)) => Verified::unread(format!(
                "/health on port {port} gave no answer before the cycle, so the start the \
                 runner says now cannot be told from the one it had"
            )),
            (Ok(_), _, _) => Verified::unread(format!(
                "the runner on port {port} does not say when its service started: it is older \
                 than this smix, so a restart inside the same process cannot be told from none"
            )),
        },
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

/// Whether the recorded process is still there, and still the same one.
fn still_runs(proc: &ProcIdentity) -> Result<bool, String> {
    smix_lease::holder::probe_checked(proc)
        .map(|probe| probe.pid_exists && probe.identity_matches)
        .map_err(|e| e.to_string())
}

/// Whether no ledger but `id`'s records something running on `port`.
fn only_one_on(port: u16, id: &str) -> bool {
    leases().is_ok_and(|leases| {
        smix_capsule::runner_rows::live_on_port_except(&leases, port, id)
            .first()
            .is_none()
    })
}

/// The runner `runner cycle` is about to restart on `port`, `id`'s when
/// one was named: the process its row names and what its port says of its
/// start, read before the cycle.
pub(crate) struct Cycle {
    id: Option<String>,
    port: u16,
    was: Result<Option<ProcIdentity>, String>,
    start: Start,
}

impl Cycle {
    pub(crate) async fn before(id: Option<&str>, port: u16) -> Self {
        let recorded = row(id, Some(port));
        // the cycle refuses a port it finds no runner recorded on, or
        // another device's too, and such a port is sent nothing
        let start = match &recorded {
            Ok(Some((id, _, _))) if only_one_on(port, id) => {
                let look = || std::future::ready(Ok::<_, Infallible>(Start::read(port)));
                let Ok(looked) = looked::until(look, |start| *start != Start::CutShort).await;
                looked.read
            }
            Ok(Some(_) | None) | Err(_) => Start::Silent,
        };
        Self {
            id: id.map(str::to_string),
            port,
            was: recorded.map(|r| r.map(|(_, _, proc)| proc)),
            start,
        }
    }

    /// `runner cycle` restarted it.
    pub(crate) async fn done(self) {
        let recorded = row(self.id.as_deref(), Some(self.port));
        let on = match (&recorded, &self.id) {
            (_, Some(id)) => device(id),
            (Ok(Some((id, _, _))), None) => device(id),
            (Ok(None) | Err(_), None) => None,
        };
        let before = match &self.was {
            Ok(Some(was)) => Some(fields!({
                "pid": was.pid, "startedAt": was.started_at, "startedAtMs": self.start.ms(),
            })),
            Ok(None) | Err(_) => None,
        };
        let now = recorded.map(|r| r.map(|(_, port, proc)| (port, proc)));
        let port = now
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .map_or(self.port, |(port, _)| *port);
        let looked = Start::after_a_cycle(self.start, || Start::read(port)).await;
        let (after, verified) = cycled(self.port, self.was, self.start, now, looked, still_runs);
        let result = changes::RUNNER_CYCLE.done(on, verified);
        let result = match before {
            Some(before) => result.before(&before),
            None => result,
        };
        result
            .after_read(after.as_ref())
            .looked(Some(looked.took))
            .print();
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
