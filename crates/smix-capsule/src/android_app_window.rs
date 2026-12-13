//! Waiting until a runner can read the window of an app that was just
//! started.
//!
//! `am start -W` returns at the app's first frame, and the window manager
//! has the app focused by then. The accessibility window list the runner
//! reads is later: measured at 42 to 418 ms behind on one image, and a
//! screen read in that gap finds the launcher and system UI only.

use smix_adb::wait::Deadline;
use std::time::{Duration, Instant};

use crate::android_foreground::{Screen, Step, describe, next_step, parse_windows};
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
    await_with(app, WITHIN, LOOK_AGAIN, ELSEWHERE_FOR, || {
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
        Ok(Screen {
            resumed: resumed_in(dump)?,
            windows,
        })
    })
}

/// The package `adb shell dumpsys activity activities` names as resumed;
/// `None` only when the dump was read and names none.
fn resumed_in(dump: std::io::Result<std::process::Output>) -> Result<Option<String>, String> {
    const UNREAD: &str = "so which app is resumed was not read";
    let out = dump.map_err(|e| format!("adb shell dumpsys activity activities: {e}, {UNREAD}"))?;
    if !out.status.success() {
        return Err(format!(
            "adb shell dumpsys activity activities failed ({}), {UNREAD}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let dump = String::from_utf8_lossy(&out.stdout);
    Ok(smix_adb::parse_resumed_activity(&dump).map(|(package, _)| package))
}

/// What stopped the wait for an Android app's window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotListed {
    /// The runner's window list or the activity manager could not be read.
    Unread(String),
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
            | Self::Elsewhere(why)
            | Self::NotWithin(why)
            | Self::SystemInFront(why) => why,
        }
    }
}

fn await_with(
    app: &str,
    within: Duration,
    look_again: Duration,
    elsewhere_for: Duration,
    mut read: impl FnMut() -> Result<Screen, String>,
) -> Result<(), NotListed> {
    let deadline = Deadline::after(within);
    let mut elsewhere: Option<(Instant, String)> = None;
    loop {
        let look = deadline.look();
        let looked = Instant::now();
        let screen = read().map_err(NotListed::Unread)?;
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
        if deadline.passed_by(look) {
            return Err(not_listed(app, &step, &screen, within));
        }
        std::thread::sleep(look_again);
    }
}

fn not_listed(app: &str, step: &Step, screen: &Screen, within: Duration) -> NotListed {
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
    match step {
        Step::CollapseShade | Step::Refuse(_) => NotListed::SystemInFront(why),
        Step::BringForward { .. } | Step::Covered { .. } | Step::NotYet | Step::Ready => {
            NotListed::NotWithin(why)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::android_foreground::Window;

    const APP: &str = "dev.smix.fixture";

    fn window(package: &str, kind: u64, focused: bool) -> Window {
        Window {
            kind,
            package: package.to_string(),
            readable: true,
            focused,
        }
    }

    fn launcher_only() -> Screen {
        Screen {
            resumed: Some(APP.to_string()),
            windows: vec![
                window("com.android.launcher3", 1, false),
                window("com.android.systemui", 3, false),
            ],
        }
    }

    fn listed() -> Screen {
        let mut screen = launcher_only();
        screen.windows.push(window(APP, 1, true));
        screen
    }

    const LONG: Duration = Duration::from_secs(5);

    fn elsewhere() -> Screen {
        let mut screen = listed();
        screen.resumed = Some("com.example.other".to_string());
        screen
    }

    fn exited(code: i32, stdout: &str, stderr: &str) -> std::io::Result<std::process::Output> {
        use std::os::unix::process::ExitStatusExt;
        Ok(std::process::Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: stdout.into(),
            stderr: stderr.into(),
        })
    }

    #[test]
    fn the_wait_ends_at_the_first_read_that_lists_the_app() {
        let mut reads = 0;
        let waited = await_with(APP, LONG, Duration::ZERO, LONG, || {
            reads += 1;
            Ok(if reads < 3 { launcher_only() } else { listed() })
        });
        assert_eq!(waited, Ok(()));
        assert_eq!(reads, 3);
    }

    #[test]
    fn an_app_never_listed_is_said_with_the_windows_that_were() {
        let mut reads = 0;
        let why = await_with(
            APP,
            Duration::from_millis(30),
            Duration::from_millis(5),
            LONG,
            || {
                reads += 1;
                Ok(launcher_only())
            },
        )
        .unwrap_err();
        let why = why.why();
        assert!(reads >= 2, "read {reads} time(s)");
        assert!(
            why.contains("no readable window of dev.smix.fixture"),
            "{why}"
        );
        assert!(why.contains("it never appeared"), "{why}");
        assert!(why.contains("com.android.launcher3"), "{why}");
    }

    #[test]
    fn another_app_resumed_when_the_time_is_up_is_named() {
        let why = await_with(
            APP,
            Duration::ZERO,
            Duration::ZERO,
            LONG,
            || Ok(elsewhere()),
        )
        .unwrap_err();
        let why = why.why();
        assert!(why.contains("com.example.other is resumed"), "{why}");
        let none = await_with(APP, Duration::ZERO, Duration::ZERO, LONG, || {
            let mut screen = listed();
            screen.resumed = None;
            Ok(screen)
        })
        .unwrap_err();
        assert!(matches!(none, NotListed::NotWithin(_)), "{none:?}");
        let none = none.why();
        assert!(none.contains("names no resumed app"), "{none}");
    }

    #[test]
    fn another_app_that_stays_resumed_ends_the_wait_before_its_limit() {
        let started = Instant::now();
        let mut reads = 0;
        let stays = Duration::from_millis(40);
        let why = await_with(APP, LONG, Duration::from_millis(5), stays, || {
            reads += 1;
            Ok(elsewhere())
        })
        .unwrap_err();
        assert!(matches!(why, NotListed::Elsewhere(_)), "{why:?}");
        let why = why.why();
        assert!(
            why.contains("com.example.other is resumed, not dev.smix.fixture"),
            "{why}"
        );
        assert!(reads >= 2, "read {reads} time(s)");
        let took = started.elapsed();
        assert!(
            took < Duration::from_secs(4),
            "the wait ran {took:?} of its 5s with another app resumed at every look"
        );
    }

    #[test]
    fn an_app_resumed_after_another_was_is_still_waited_for() {
        let mut reads = 0;
        let stays = Duration::from_millis(200);
        let waited = await_with(APP, LONG, Duration::from_millis(5), stays, || {
            reads += 1;
            Ok(if reads < 4 { elsewhere() } else { listed() })
        });
        assert_eq!(waited, Ok(()));
        assert_eq!(reads, 4);
    }

    #[test]
    fn a_read_that_failed_ends_the_wait_with_what_failed() {
        let unanswered = "the runner did not answer /windows".to_string();
        let why = await_with(APP, LONG, Duration::ZERO, LONG, || Err(unanswered.clone()));
        assert_eq!(why, Err(NotListed::Unread(unanswered)));
    }

    #[test]
    fn a_dump_that_was_not_read_is_not_a_dump_naming_nothing() {
        let named = "  ResumedActivity: ActivityRecord{27c287f u0 dev.smix.fixture/.Main t12}\n";
        assert_eq!(resumed_in(exited(0, named, "")), Ok(Some(APP.to_string())));
        assert_eq!(resumed_in(exited(0, "mFocusedApp=null\n", "")), Ok(None));
        let failed = resumed_in(exited(1, "", "error: device offline\n")).unwrap_err();
        assert!(
            failed.contains("device offline") && failed.contains("was not read"),
            "{failed}"
        );
        let stuck = std::io::Error::new(std::io::ErrorKind::TimedOut, "gave no answer within 10s");
        let unanswered = resumed_in(Err(stuck)).unwrap_err();
        assert!(
            unanswered.contains("gave no answer") && unanswered.contains("was not read"),
            "{unanswered}"
        );
    }

    #[test]
    fn system_ui_holding_focus_is_reported_at_the_deadline() {
        let not = await_with(APP, Duration::ZERO, Duration::ZERO, LONG, || {
            Ok(Screen {
                resumed: Some(APP.into()),
                windows: vec![window("com.android.systemui", 3, true)],
            })
        })
        .unwrap_err();
        assert!(matches!(not, NotListed::SystemInFront(_)), "{not:?}");
        assert!(not.why().contains("system UI holds the focus"), "{not:?}");
    }
}
