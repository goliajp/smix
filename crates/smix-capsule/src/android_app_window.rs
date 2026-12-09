//! Waiting until a runner can read the window of an app that was just
//! started.
//!
//! `am start -W` returns at the app's first frame, and the window manager
//! has the app focused by then. The accessibility window list the runner
//! reads is later: measured at 42 to 418 ms behind on one image, and a
//! screen read in that gap finds the launcher and system UI only.

use smix_adb::wait::Deadline;
use std::time::Duration;

use crate::android_foreground::{Screen, Step, describe, next_step, parse_windows};
use crate::runner_android::{get_body, resumed_package};

/// How long the app's window may take to be listed: the same ceiling a
/// runner's bring-up gives the screen to settle.
pub const WITHIN: Duration = Duration::from_secs(20);
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// Wait until the runner on `port` lists a readable window of `app` and
/// the platform says `app` is resumed.
///
/// # Errors
///
/// What was read instead when [`WITHIN`] ran out, or that the runner
/// could not be asked.
pub fn await_listed(serial: &str, port: u16, app: &str) -> Result<(), String> {
    await_with(app, WITHIN, LOOK_AGAIN, || {
        let windows = parse_windows(&get_body(port, "/windows").ok()?)?;
        Some(Screen {
            resumed: resumed_package(serial),
            windows,
        })
    })
}

fn await_with(
    app: &str,
    within: Duration,
    look_again: Duration,
    mut read: impl FnMut() -> Option<Screen>,
) -> Result<(), String> {
    let deadline = Deadline::after(within);
    loop {
        let look = deadline.look();
        let Some(screen) = read() else {
            return Err(
                "the runner did not answer /windows, so its window list was not read".to_string(),
            );
        };
        let step = next_step(&screen, Some(app), false);
        if step == Step::Ready {
            return Ok(());
        }
        if deadline.passed_by(look) {
            return Err(not_listed(app, &step, &screen, within));
        }
        std::thread::sleep(look_again);
    }
}

fn not_listed(app: &str, step: &Step, screen: &Screen, within: Duration) -> String {
    let instead = match step {
        Step::BringForward { was, .. } => format!(
            "the platform says {} is resumed",
            was.as_deref().unwrap_or("nothing")
        ),
        Step::Covered { by } => format!("a window of {by} holds the focus in front of it"),
        Step::CollapseShade | Step::Refuse(_) => {
            "system UI holds the focus and no app window can be read".to_string()
        }
        Step::NotYet | Step::Ready => "it never appeared".to_string(),
    };
    format!(
        "the runner's window list had no readable window of {app} within {}s of the launch: \
         {instead} (windows: {})",
        within.as_secs(),
        describe(&screen.windows)
    )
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

    #[test]
    fn the_wait_ends_at_the_first_read_that_lists_the_app() {
        let mut reads = 0;
        let waited = await_with(APP, Duration::from_secs(5), Duration::ZERO, || {
            reads += 1;
            Some(if reads < 3 { launcher_only() } else { listed() })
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
            || {
                reads += 1;
                Some(launcher_only())
            },
        )
        .unwrap_err();
        assert!(reads >= 2, "read {reads} time(s)");
        assert!(
            why.contains("no readable window of dev.smix.fixture"),
            "{why}"
        );
        assert!(why.contains("it never appeared"), "{why}");
        assert!(why.contains("com.android.launcher3"), "{why}");
    }

    #[test]
    fn another_app_resumed_is_named() {
        let why = await_with(APP, Duration::ZERO, Duration::ZERO, || {
            let mut screen = listed();
            screen.resumed = Some("com.example.other".to_string());
            Some(screen)
        })
        .unwrap_err();
        assert!(why.contains("com.example.other is resumed"), "{why}");
    }

    #[test]
    fn another_app_that_stays_resumed_ends_the_wait_before_its_limit() {
        let started = std::time::Instant::now();
        let why = await_with(
            APP,
            Duration::from_secs(5),
            Duration::from_millis(5),
            || {
                let mut screen = listed();
                screen.resumed = Some("com.example.other".to_string());
                Some(screen)
            },
        )
        .unwrap_err();
        assert!(why.contains("com.example.other"), "{why}");
        let took = started.elapsed();
        assert!(
            took < Duration::from_secs(4),
            "the wait ran {took:?} of its 5s with another app resumed at every look"
        );
    }

    #[test]
    fn a_runner_that_cannot_be_asked_is_not_a_listed_app() {
        let why = await_with(APP, Duration::from_secs(5), Duration::ZERO, || None).unwrap_err();
        assert!(why.contains("did not answer /windows"), "{why}");
    }
}
