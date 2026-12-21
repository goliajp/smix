//! The launch read on Android: the activity manager's resumed activity and,
//! with a runner up, its window list, judged one look at a time by
//! [`smix_adb::front::judge`]; how long to look and what the looks come to
//! is decided here.

use std::time::Duration;

use serde_json::json;
use smix_adb::front::{self, Judged, Look, WindowList};
use smix_adb::{Resumed, parse_resumed};
use smix_driver::ReadOutcome;
use smix_driver::looked::{self, AtDeadline, Unverified};
use smix_error::FailureCode;
use smix_runner_wire::ReadValue;
use tokio::time::Instant;

use super::{Asked, Drew, LaunchRead, LifecycleReads};

/// How long the app may take to be in front with a runner up: the ceiling a
/// runner's bring-up gives the screen to settle.
pub(super) const WITHIN: Duration = Duration::from_secs(20);
/// How long another app may stay resumed, after the launch drew, before the
/// looking ends: the screen the launch led to does not change by being
/// looked at again.
pub(super) const OTHER_FOR: Duration = Duration::from_secs(2);
const LOOK_AGAIN: Duration = Duration::from_millis(50);

const DUMPSYS: &str = "adb dumpsys activity";
const WINDOWS: &str = "the runner's window list";

/// One look, judged, with what it read of the resumed activity.
#[derive(Debug, Clone)]
struct Seen {
    judged: Judged,
    /// The package and task resumed, when one was named.
    resumed: Option<(String, Option<u32>)>,
}

impl Seen {
    fn value(&self) -> ReadValue {
        ReadValue::of(json!({ "resumed": self.resumed.as_ref().map(|(p, _)| p) }))
    }

    /// The package resumed, in words.
    fn named(&self) -> String {
        match &self.resumed {
            Some((package, _)) => format!("{package} resumed"),
            None => "no activity resumed".to_owned(),
        }
    }

    /// Another app resumed: the one the 2 s are counted for.
    fn other(&self) -> Option<&(String, Option<u32>)> {
        match self.judged {
            Judged::Elsewhere { .. } | Judged::OwnerNotTold { .. } => self.resumed.as_ref(),
            _ => None,
        }
    }
}

pub(super) async fn launched(asked: &Asked<'_>, reads: &dyn LifecycleReads) -> LaunchRead {
    let began = Instant::now();
    let user = reads.current_user(asked.device).await.ok().flatten();
    let judging = front::Asked {
        front: asked.front,
        user,
    };
    let bound = if asked.runner.is_some() {
        WITHIN
    } else {
        looked::BOUND
    };
    let mut in_front_since: Option<Instant> = None;
    let mut other_since: Option<Instant> = None;
    let mut previous: Option<Seen> = None;
    let (seen, verdict) = loop {
        let at = Instant::now();
        let seen = look(asked, reads, &judging).await;
        match &seen.judged {
            Judged::Unread { why } => break (seen.clone(), Err(Unverified::unread(why.clone()))),
            Judged::InFront { .. } => {
                let since = *in_front_since.get_or_insert(at);
                if asked.runner.is_some() || at.duration_since(since) >= looked::STAYS {
                    break (seen, Ok(()));
                }
            }
            _ => in_front_since = None,
        }
        other_since = match (seen.other(), previous.as_ref().and_then(Seen::other)) {
            (Some(now), Some(was)) if now == was => other_since,
            (Some(_), _) => Some(at),
            (None, _) => None,
        };
        if let Some(since) = other_since
            && asked.drew == Drew::Drawn
            && at.duration_since(since) >= OTHER_FOR
        {
            let verdict = settled_elsewhere(&seen);
            break (seen, Err(verdict));
        }
        if in_front_since.is_none() && at.duration_since(began) >= bound {
            let verdict = at_the_bound(&seen, previous.as_ref());
            break (seen, Err(verdict));
        }
        previous = Some(seen);
        tokio::time::sleep(LOOK_AGAIN).await;
    };
    let verdict = match verdict {
        Err(not) if not.read_outcome() == ReadOutcome::Differs => {
            Err(attributed(asked, user, not, reads).await)
        }
        verdict => verdict,
    };
    let matched = verdict.is_ok();
    let over = match &seen.judged {
        Judged::InFront { over } => over.clone(),
        _ => None,
    };
    let mut read_through = vec![DUMPSYS];
    if asked.runner.is_some() {
        read_through.push(WINDOWS);
    }
    LaunchRead {
        running: (matched && !asked.hands_over()).then(|| asked.launched.to_owned()),
        front: seen.resumed.map(|(package, _)| package),
        read_through,
        over,
        took: began.elapsed(),
        read_once: matched && asked.runner.is_some(),
        verdict,
    }
}

async fn look(asked: &Asked<'_>, reads: &dyn LifecycleReads, judging: &front::Asked<'_>) -> Seen {
    let dump = reads.activity_dump(asked.device).await;
    let windows = match asked.runner {
        None => WindowList::NoRunner,
        Some(runner) => match reads.windows(runner).await {
            Ok(windows) => WindowList::Read(windows),
            Err(why) => WindowList::Unread(why),
        },
    };
    let resumed = match dump.as_deref().map(parse_resumed) {
        Ok(Resumed::Named { package, task, .. }) => Some((package, task)),
        _ => None,
    };
    let look = Look { dump, windows };
    Seen {
        judged: front::judge(&look, judging),
        resumed,
    }
}

/// Another app stayed resumed for [`OTHER_FOR`] after the launch drew.
fn settled_elsewhere(seen: &Seen) -> Unverified {
    match &seen.judged {
        Judged::Elsewhere { package, read } => Unverified::differs(
            FailureCode::AppNotInForeground.usual_cause(),
            read.clone(),
            format!(
                "{package} has been resumed for {} s after the launch drew",
                OTHER_FOR.as_secs()
            ),
        ),
        Judged::OwnerNotTold { why, .. } => Unverified::unread(format!(
            "{why} ({} s after the launch drew)",
            OTHER_FOR.as_secs()
        )),
        other => Unverified::unread(format!("{other:?}")),
    }
}

/// What the last two looks come to at the bound; the last was not in front.
fn at_the_bound(last: &Seen, previous: Option<&Seen>) -> Unverified {
    let changed = |why: &str| match previous {
        Some(older) if older.value() != last.value() => {
            Unverified::still_changing(why.to_owned(), older.value(), last.value())
        }
        _ => Unverified::unread(why.to_owned()),
    };
    match &last.judged {
        Judged::Elsewhere { .. } | Judged::NoneResumed { .. } => Unverified::at_the_deadline(
            (last, previous),
            FailureCode::AppNotInForeground.usual_cause(),
            Seen::value,
            |at| {
                let resumed = match &last.resumed {
                    Some((package, _)) => format!("{package} is resumed"),
                    None => "no activity is resumed".to_owned(),
                };
                match at {
                    AtDeadline::Same => looked::for_the_bound(format_args!("{resumed},")),
                    AtDeadline::OneLook => resumed,
                    AtDeadline::Changed(older) => looked::at_two_looks(older.named(), last.named()),
                }
            },
            |a, b| a.value() == b.value() && same_kind(&a.judged, &b.judged),
        ),
        Judged::OwnerNotTold { why, .. }
        | Judged::NotYet { why }
        | Judged::SystemUi { why }
        | Judged::Unread { why } => changed(why),
        Judged::InFront { .. } => Unverified::unread("in front at the last look"),
    }
}

fn same_kind(a: &Judged, b: &Judged) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// The app expected in front read not in front, held against its process:
/// one with a pid for the user of the launch is behind another, one with no
/// process of any name of its package is not running, and anything else is
/// not told. The app judged is the one expected in front, never the
/// launched one when another was named.
async fn attributed(
    asked: &Asked<'_>,
    user: Option<u32>,
    not: Unverified,
    reads: &dyn LifecycleReads,
) -> Unverified {
    let Some(read) = not.read().cloned() else {
        return not;
    };
    let (app, serial, why) = (asked.front, asked.device, not.why());
    let pids = match reads.pids(serial, app).await {
        Ok(pids) => pids,
        Err(e) => {
            return Unverified::unread(format!(
                "{why}; whether {app} has a process was not read: {e}"
            ));
        }
    };
    if let Some(&pid) = pids.first() {
        return match reads.user_of(serial, pid).await {
            Ok(Some(of)) if Some(of) == user => not,
            Ok(of) => Unverified::unread(format!(
                "{why}; {app} has process {pid}, run for {}, and the launch was for {}",
                user_words(of),
                user_words(user)
            )),
            Err(e) => Unverified::unread(format!(
                "{why}; {app} has process {pid}, and whose it is was not read: {e}"
            )),
        };
    }
    match reads.processes_named(serial, &format!("{app}:")).await {
        Ok(names) if names.is_empty() => Unverified::differs(
            FailureCode::AppNotRunning.usual_cause(),
            read,
            format!("{why}; {app} has no process (pidof, ps -A)"),
        ),
        Ok(names) => Unverified::unread(format!(
            "{why}; {app} has no process of its own name, and {} is still listed",
            names.join(", ")
        )),
        Err(e) => Unverified::unread(format!(
            "{why}; pidof found no process named {app}, and its other names were not read: {e}"
        )),
    }
}

fn user_words(user: Option<u32>) -> String {
    user.map_or_else(
        || "a user that was not read".to_owned(),
        |u| format!("user {u}"),
    )
}
