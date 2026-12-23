//! What the activity manager said of the app in front, where another than
//! the one asked for was read there.

use serde_json::json;
use smix_adb::{AdbClient, Resumed};
use smix_driver::looked::Unverified;
use smix_error::FailureCode;
use smix_runner_wire::{ReadOutcome, ReadValue};

use crate::outcome::looked::{self, AtDeadline};

/// The package a read names as resumed.
pub(crate) fn package(resumed: &Resumed) -> Option<&str> {
    match resumed {
        Resumed::Named { package, .. } => Some(package),
        Resumed::NoneResumed | Resumed::EmptyDump | Resumed::NoLine | Resumed::Unparsed => None,
    }
}

/// A read that says which app is in front, or that none is.
fn says_what_is_in_front(resumed: &Resumed) -> bool {
    match resumed {
        Resumed::Named { .. } | Resumed::NoneResumed => true,
        Resumed::EmptyDump | Resumed::NoLine | Resumed::Unparsed => false,
    }
}

/// What one of two different reads said; both say what is in front.
fn one_of_two(resumed: &Resumed) -> String {
    package(resumed).map_or_else(
        || "no activity is resumed".to_owned(),
        |package| format!("{package} is resumed"),
    )
}

/// What the last looks read of an app that was read in front and lost.
pub(crate) fn now_resumed(now: &Resumed, at: AtDeadline<'_, Resumed>) -> String {
    if let AtDeadline::Changed(older) = at {
        return looked::read_before_then(one_of_two(older), one_of_two(now));
    }
    match now {
        Resumed::Named { package, .. } => format!("{package} is resumed"),
        Resumed::NoneResumed => "it names no resumed activity".into(),
        Resumed::EmptyDump => "its dump is empty".into(),
        Resumed::NoLine => "its dump has no `ResumedActivity:` line".into(),
        Resumed::Unparsed => "its `ResumedActivity:` line names no component smix can read".into(),
    }
}

/// What `adb dumpsys activity` did, of an app its last looks did not have
/// in front: the words that follow its name.
pub(crate) fn said_resumed(now: &Resumed, app: &str, at: AtDeadline<'_, Resumed>) -> String {
    if let AtDeadline::Changed(older) = at {
        return format!(
            "said {}",
            looked::at_two_looks(one_of_two(older), one_of_two(now))
        );
    }
    match now {
        Resumed::Named { package, .. } => format!("says {package} is resumed, not {app}"),
        Resumed::NoneResumed => "names no resumed activity".into(),
        Resumed::EmptyDump => "gave an empty dump".into(),
        Resumed::NoLine => "gave a dump with no `ResumedActivity:` line".into(),
        Resumed::Unparsed => {
            "gave a `ResumedActivity:` line that names no component smix can read".into()
        }
    }
}

/// What the last looks at the resumed activity came to where the app asked
/// for was not it. A dump that says nothing of the app in front is no read
/// of it; `key` names the package in the value read.
pub(crate) fn resumed_otherwise(
    (now, previous): (&Resumed, Option<&Resumed>),
    key: &str,
    words: impl Fn(AtDeadline<'_, Resumed>) -> String,
) -> Unverified {
    if !says_what_is_in_front(now) {
        return Unverified::unread(words(AtDeadline::Same));
    }
    Unverified::at_the_deadline(
        (now, previous.filter(|r| says_what_is_in_front(r))),
        FailureCode::AppNotInForeground.usual_cause(),
        |resumed| ReadValue::of(json!({ key: package(resumed) })),
        words,
        |a, b| package(a) == package(b),
    )
}

/// `not`, an app read as not in front, held against whether the app has a
/// process: one that has is behind another, and of one that has none it is
/// not known whether it ended.
pub(crate) async fn not_in_front(
    adb: &AdbClient,
    serial: &str,
    app: &str,
    not: Unverified,
) -> Unverified {
    if not.read_outcome() == ReadOutcome::Unread {
        return not;
    }
    let running = adb.process_running(serial, app).await;
    behind_or_unknown(not, running.map_err(|e| e.to_string()), app)
}

fn behind_or_unknown(not: Unverified, running: Result<bool, String>, app: &str) -> Unverified {
    match running {
        Ok(true) => not,
        // pidof matches one process name, and an app can run under others
        Ok(false) => Unverified::unread(format!(
            "{}; pidof found no process named {app}, which does not tell an app that ended from \
             one whose process has another name",
            not.why()
        )),
        Err(e) => Unverified::unread(format!(
            "{}; whether {app} has a process was not read: {e}",
            not.why()
        )),
    }
}

#[cfg(test)]
mod tests;
