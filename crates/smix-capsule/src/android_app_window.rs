//! Waiting until a runner can read the window of an app that was just
//! started.
//!
//! `am start -W` returns at the app's first frame, and the window manager
//! has the app focused by then. The accessibility window list the runner
//! reads is later: measured at 42 to 418 ms behind on one image, and a
//! screen read in that gap finds the launcher and system UI only.

use std::time::{Duration, Instant};

use smix_adb::Resumed;

use crate::android_bring_back::{Clock, Deadline, SystemClock};
use crate::android_foreground::{Screen, Step, Window, describe, next_step, parse_windows};
use crate::runner_android::{NoBody, get_body};

/// How long the app's window may take to be listed: the same ceiling a
/// runner's bring-up gives the screen to settle.
pub const WITHIN: Duration = Duration::from_secs(20);
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// How long one other app may stay resumed before the wait ends. `am
/// start -W` returns with the app resumed; another package resumed after
/// that (a permission dialog's, a browser the app opened) is the screen
/// the launch led to, and it does not change by being looked at again.
const ELSEWHERE_FOR: Duration = Duration::from_secs(2);

/// Wait until the runner on `port` lists a readable window of `app` and
/// the platform says `app` is resumed.
///
/// # Errors
///
/// What was read instead when [`WITHIN`] ran out or another app stayed
/// resumed, or which of the two reads failed.
pub fn await_listed(serial: &str, port: u16, app: &str) -> Result<(), NotListed> {
    await_with(&SystemClock, app, WITHIN, LOOK_AGAIN, ELSEWHERE_FOR, || {
        let body = get_body(port, "/windows").map_err(|e| match e {
            NoBody::NoAnswer => {
                smix_runner_client::recorded_and_unanswered(port, "its window list")
            }
            NoBody::ImpossibleLength { .. } => {
                format!("{e} (/windows), so its window list was not read")
            }
        })?;
        let windows = parse_windows(&body).ok_or_else(|| {
            "the runner answered /windows with something that is not a window list, so its \
             windows were not read"
                .to_string()
        })?;
        // given up after the limit every host query has: a stuck adb
        // would otherwise hold the wait past its own
        let dump = smix_lease::query::query(smix_adb::device_command(serial).args([
            "shell",
            "dumpsys",
            "activity",
            "activities",
        ]));
        Ok(Look {
            resumed: resumed_in(dump)?,
            windows,
        })
    })
}

/// One look: what the activity manager said of the app in front, beside the
/// windows the runner listed.
struct Look {
    resumed: Resumed,
    windows: Vec<Window>,
}

impl Look {
    fn screen(self) -> (Screen, Option<&'static str>) {
        let (package, unnamed) = match self.resumed {
            Resumed::Named { package, .. } => (Some(package), None),
            Resumed::NoneResumed => (None, None),
            Resumed::EmptyDump => (None, Some("the activity manager gave an empty dump")),
            Resumed::NoLine => (
                None,
                Some("the activity manager gave a dump with no `ResumedActivity:` line"),
            ),
            Resumed::Unparsed => (
                None,
                Some(
                    "the activity manager gave a `ResumedActivity:` line that names no \
                     component smix can read",
                ),
            ),
        };
        let screen = Screen {
            resumed: package,
            windows: self.windows,
        };
        (screen, unnamed)
    }
}

/// What `adb shell dumpsys activity activities` says is resumed. A dump
/// that came and cannot be read is said as that, apart from one that names
/// no activity.
fn resumed_in(dump: std::io::Result<std::process::Output>) -> Result<Resumed, String> {
    const UNREAD: &str = "so which app is resumed was not read";
    let out = dump.map_err(|e| format!("adb shell dumpsys activity activities: {e}, {UNREAD}"))?;
    if !out.status.success() {
        return Err(format!(
            "adb shell dumpsys activity activities failed ({}), {UNREAD}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let dump = String::from_utf8_lossy(&out.stdout);
    Ok(smix_adb::parse_resumed(&dump))
}

/// What stopped the wait for an Android app's window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotListed {
    /// The runner's window list or the activity manager could not be read,
    /// which ended the wait at that look.
    Unread(String),
    /// The wait ran out and its last looks do not say what is in front: two
    /// read different things, there was time for one only, or the last could
    /// not be read for the app that is resumed.
    NotJudged(String),
    /// Another app stayed resumed.
    Elsewhere(String),
    /// No readable window of the requested app appeared before the deadline.
    NotWithin(String),
    /// System UI held the focus.
    SystemInFront(String),
}

impl NotListed {
    /// What was read or which read failed.
    pub fn why(&self) -> &str {
        match self {
            Self::Unread(why)
            | Self::NotJudged(why)
            | Self::Elsewhere(why)
            | Self::NotWithin(why)
            | Self::SystemInFront(why) => why,
        }
    }
}

fn await_with(
    clock: &impl Clock,
    app: &str,
    within: Duration,
    look_again: Duration,
    elsewhere_for: Duration,
    mut read: impl FnMut() -> Result<Look, String>,
) -> Result<(), NotListed> {
    let deadline = Deadline::after(clock, within);
    let mut elsewhere: Option<(Instant, String)> = None;
    let mut previous: Option<(NotListed, String)> = None;
    loop {
        let looked = clock.now();
        let (screen, unnamed) = read().map_err(NotListed::Unread)?.screen();
        let step = next_step(&screen, Some(app), false);
        if step == Step::Ready {
            return Ok(());
        }
        let other = match &step {
            Step::BringForward { was, .. } => was.clone(),
            _ => None,
        };
        elsewhere = match (other, elsewhere) {
            (Some(now), Some((since, was))) if now == was => Some((since, was)),
            (Some(now), _) => Some((looked, now)),
            (None, _) => None,
        };
        if let Some((since, other)) = &elsewhere
            && looked.duration_since(*since) >= elsewhere_for
        {
            return Err(NotListed::Elsewhere(format!(
                "the platform has said {other} is resumed, not {app}, for {}s since the \
                 launch, so the wait for a window of {app} ended there (windows: {})",
                elsewhere_for.as_secs(),
                describe(&screen.windows)
            )));
        }
        let now = not_listed(app, &step, (&screen, unnamed), within);
        if deadline.passed_by(looked) {
            return Err(at_the_deadline(now, previous));
        }
        previous = Some(now);
        clock.sleep(look_again);
    }
}

/// What one look that did not find the window read: the variant it ends the
/// wait with when the look before read the same, and the words for it.
/// `unnamed` is why the resumed app could not be read; a look that turns on
/// it read nothing to judge.
fn not_listed(
    app: &str,
    step: &Step,
    (screen, unnamed): (&Screen, Option<&str>),
    within: Duration,
) -> (NotListed, String) {
    if let (Step::BringForward { .. }, Some(unnamed)) = (step, unnamed) {
        let why = format!(
            "whether {app} is in front was not read within {}s of the launch: {unnamed} \
             (windows: {})",
            within.as_secs(),
            describe(&screen.windows)
        );
        return (NotListed::NotJudged(why), unnamed.to_string());
    }
    let instead = match step {
        Step::BringForward { was, .. } => match was {
            Some(other) => format!("the platform says {other} is resumed"),
            None => "the platform names no resumed app".to_string(),
        },
        Step::Covered { by } => format!("a window of {by} holds the focus in front of it"),
        Step::CollapseShade | Step::Refuse(_) => {
            "system UI holds the focus and no app window can be read".to_string()
        }
        Step::NotYet | Step::Ready => "it never appeared".to_string(),
    };
    let why = format!(
        "the runner's window list had no readable window of {app} within {}s of the launch: \
         {instead} (windows: {})",
        within.as_secs(),
        describe(&screen.windows)
    );
    let not = match step {
        Step::CollapseShade | Step::Refuse(_) => NotListed::SystemInFront(why),
        Step::BringForward { .. } | Step::Covered { .. } | Step::NotYet | Step::Ready => {
            NotListed::NotWithin(why)
        }
    };
    (not, instead)
}

/// The last look is the answer when the look before it read the same; two
/// different ones are a screen still changing, which is no answer.
fn at_the_deadline(
    (now, instead): (NotListed, String),
    previous: Option<(NotListed, String)>,
) -> NotListed {
    match previous {
        Some((_, before)) if before == instead => now,
        Some((_, before)) => {
            NotListed::NotJudged(format!("{}; at the look before, {before}", now.why()))
        }
        None => NotListed::NotJudged(format!(
            "{}; there was time for one look, so whether it still changes is not known",
            now.why()
        )),
    }
}

#[cfg(test)]
mod tests;
