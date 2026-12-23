//! What the host reads after a runner was restarted.

use super::{Object, device, leases, row, serving, still_runs};
use crate::outcome::{Verified, changes, fields, looked};
use smix_capsule::runner::{HealthDetail, SOFT_CYCLE_GRACE};
use smix_driver::looked::{AtDeadline, Unverified};
use smix_error::Cause;
use smix_lease::ProcIdentity;
use smix_runner_wire::ReadValue;
use std::convert::Infallible;
use std::time::Duration;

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

    fn value(&self) -> ReadValue {
        match self {
            Self::Silent => ReadValue::word("silent"),
            Self::CutShort => ReadValue::word("cut short"),
            Self::Unsaid => ReadValue::word("unsaid"),
            Self::At(ms) => ReadValue::of((*ms).into()),
        }
    }

    fn said(self) -> String {
        match self {
            Self::Silent => "no answer".into(),
            Self::CutShort => "an answer cut short".into(),
            Self::Unsaid => "an answer without a start".into(),
            Self::At(ms) => format!("the start {ms}"),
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
        (Ok(_), Start::At(was), Start::At(now)) if was == now => Unverified::at_the_deadline(
            (&start, looked.previous.as_ref()),
            Cause::Host,
            Start::value,
            |at| match at {
                AtDeadline::Changed(older) => format!(
                    "/health on port {port} read {} after the cycle, the last being the start \
                     from before it, so whether its service was restarted is not settled",
                    looked::at_two_looks(older.said(), start.said())
                ),
                AtDeadline::Same => format!(
                    "the runner on port {port} answers with the same start ({now}) as before \
                     the cycle: its service was not restarted"
                ),
                AtDeadline::OneLook => format!(
                    "the runner on port {port} answered with the same start ({now}) as before \
                     the cycle at the one look made after it"
                ),
            },
            |a, b| a == b,
        )
        .into(),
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

/// Whether no ledger but `id`'s records something running on `port`.
fn only_one_on(port: u16, id: &str) -> bool {
    leases().is_ok_and(|leases| {
        use smix_capsule::runner_rows::{any_live_on_port_except, live_on_port_except};
        let android = smix_lease::store::read(&leases, id).is_ok_and(|lease| {
            lease.is_some_and(|lease| {
                lease
                    .known_resources()
                    .any(|r| matches!(r, smix_lease::Resource::AndroidRunner { .. }))
            })
        });
        let on = if android {
            any_live_on_port_except(&leases, port, id)
        } else {
            live_on_port_except(&leases, port, id)
        };
        on.first().is_none()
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

#[cfg(test)]
mod tests;
