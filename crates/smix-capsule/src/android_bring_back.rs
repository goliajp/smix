//! Carries out what `android_foreground` decides, and reads the device
//! back after every step before taking the next one.
//!
//! The consumer who asked for this had written it into their own runner:
//! take the runner down, collapse the shade, foreground the app, wait
//! eight seconds, ask again. Every step here is theirs except two — the
//! runner is not taken down (the shade covers a working runner, and
//! cycling one is `--force`'s decision), and nothing waits a fixed time:
//! each step ends when the device says it is done, or at the deadline.

use std::time::{Duration, Instant};

use crate::android_foreground::{Screen, Step, describe, next_step};
use crate::app_unsettled::AppUnsettled;

mod device;
#[cfg(test)]
pub(crate) use device::Paused;
pub(crate) use device::{Adb, Clock, Deadline, Device, SystemClock};

/// Why the screen could not be put right, split by what the caller can
/// do about it.
#[derive(Debug)]
pub(crate) enum Unsettled {
    /// Only system UI can be read, after the shade was put away: a lock
    /// screen, or an instrumentation that sees nothing else. Cycling the
    /// runner is a fix for the second.
    Screen(String),
    /// The named app could not be put in front: not installed, no
    /// launcher entry, or it did not come up. Cycling the runner fixes
    /// none of these.
    App(AppUnsettled),
    /// A window of another package is in front of the app. Neither
    /// cycling the runner nor bringing the app forward moves it.
    Covered(String),
}

/// How long the whole settling may take. One shade and one launch fit
/// in a few seconds on the emulators this was measured on; this is the
/// ceiling for a slow device, not a wait.
const SETTLE: Duration = Duration::from_secs(20);
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// How long a window of another package may hold the focus in front of
/// an unreadable app before it is reported. A dialog that closes by itself
/// is gone well inside this; one waiting for an answer is not, and waiting
/// out the whole settle for it only delays saying so.
const COVERED_FOR: Duration = Duration::from_secs(3);

/// Put the screen right for `app`, or say why it cannot be.
///
/// `relaunch` is for a runner just brought up: it restarts the named app
/// once, which is what iOS does on bring-up. On a runner that was already
/// answering, the app is only brought forward if it is not in front.
pub(crate) fn settle(
    serial: &str,
    port: u16,
    app: Option<&str>,
    relaunch: bool,
) -> Result<(), Unsettled> {
    settle_on(&mut Adb { serial, port }, &SystemClock, app, relaunch)
}

/// [`settle`] over `device`, waiting on `clock`.
pub(crate) fn settle_on(
    device: &mut impl Device,
    clock: &impl Clock,
    app: Option<&str>,
    relaunch: bool,
) -> Result<(), Unsettled> {
    let deadline = Deadline::after(clock, SETTLE);
    let mut collapsed = false;
    let mut started = false;
    let mut covered_since: Option<Instant> = None;
    loop {
        let look = clock.now();
        // A runner too old to serve /windows, or a transport hiccup,
        // gives nothing to plan from. That is not a verdict: what came
        // after this call before it existed runs as it always did.
        let Some(screen) = device.screen() else {
            return Ok(());
        };
        let step = next_step(&screen, app, collapsed);
        if !matches!(step, Step::Covered { .. }) {
            covered_since = None;
        }
        if let Some(name) = app
            && relaunch
            && !started
            && match step {
                Step::Ready | Step::BringForward { .. } => true,
                Step::CollapseShade | Step::NotYet | Step::Covered { .. } | Step::Refuse(_) => {
                    false
                }
            }
        {
            start_app(device, clock, name, true)?;
            started = true;
            println!(
                "[runner] relaunched {name}{}",
                instead_of(screen.resumed.as_deref(), name)
            );
            await_in_front(device, clock, name, deadline)?;
            continue;
        }
        match step {
            Step::Ready => return Ok(()),
            Step::CollapseShade => {
                match device.collapse_shade() {
                    Ok(()) => {
                        println!("[runner] asked System UI to collapse the notification shade")
                    }
                    Err(error) => {
                        eprintln!("[runner] could not collapse the notification shade: {error}")
                    }
                }
                collapsed = true;
                // Whether that was enough is the planner's next answer,
                // not this wait's: it looks until an app window can be
                // read or the deadline passes, and either way asks again.
                wait_until(clock, deadline, || {
                    device.screen().is_some_and(|s| an_app_can_be_read(&s))
                });
            }
            Step::BringForward { app: name, was } => {
                if started {
                    return Err(Unsettled::App(AppUnsettled::OtherInFront { name, was }));
                }
                start_app(device, clock, &name, false)?;
                started = true;
                println!(
                    "[runner] brought {name} forward{}",
                    instead_of(was.as_deref(), &name)
                );
                await_in_front(device, clock, &name, deadline)?;
            }
            Step::NotYet => {
                if deadline.passed_by(look) {
                    return Err(Unsettled::Screen(format!(
                        "no application window became readable within {}s (windows: {})",
                        SETTLE.as_secs(),
                        describe(&screen.windows)
                    )));
                }
                clock.sleep(LOOK_AGAIN);
            }
            Step::Covered { by } => {
                let since = *covered_since.get_or_insert(look);
                if look - since >= COVERED_FOR || deadline.passed_by(look) {
                    return Err(Unsettled::Covered(covered(&by, &screen)));
                }
                clock.sleep(LOOK_AGAIN);
            }
            Step::Refuse(why) => return Err(Unsettled::Screen(why)),
        }
    }
}

fn instead_of(was: Option<&str>, name: &str) -> String {
    match was {
        Some(w) if w != name => format!(" ({w} was in front)"),
        _ => String::new(),
    }
}

/// What to say about a window of another package in front of the app.
pub(crate) fn covered(by: &str, screen: &Screen) -> String {
    format!(
        "a window of {by} holds the focus and no application window can be read \
         behind it (windows: {}) — a system dialog or an input method's own screen \
         is in front of the app. smix does not dismiss it: a BACK key would answer \
         it for whoever uses the device. Close it on the device and bring the \
         runner up again",
        describe(&screen.windows)
    )
}

fn an_app_can_be_read(screen: &Screen) -> bool {
    matches!(next_step(screen, None, false), Step::Ready)
}

fn wait_until(clock: &impl Clock, deadline: Deadline, mut done: impl FnMut() -> bool) -> bool {
    loop {
        let look = clock.now();
        if done() {
            return true;
        }
        if deadline.passed_by(look) {
            return false;
        }
        clock.sleep(LOOK_AGAIN);
    }
}

fn await_in_front(
    device: &mut impl Device,
    clock: &impl Clock,
    name: &str,
    deadline: Deadline,
) -> Result<(), Unsettled> {
    if wait_until(clock, deadline, || {
        device.resumed().as_deref() == Some(name)
    }) {
        return Ok(());
    }
    Err(Unsettled::App(AppUnsettled::NotInFront {
        name: name.to_string(),
        secs: SETTLE.as_secs(),
        now: device.resumed(),
    }))
}

/// Start `name` from its launcher entry, restarting it first when
/// `relaunch`. The launcher intent brings an existing task to the front
/// rather than stacking a new activity on it — the same thing a tap on
/// the app's icon does.
fn start_app(
    device: &mut impl Device,
    clock: &impl Clock,
    name: &str,
    relaunch: bool,
) -> Result<(), Unsettled> {
    let activity = device.launcher(name)?;
    if relaunch {
        device.force_stop(name)?;
        // Until the stopped instance's window has left the runner's list,
        // that window is what "in front" would be read from. Measured: a
        // relaunch answered while the old window was still listed, and the
        // runner's next read found only system UI.
        let gone = wait_until(clock, Deadline::after(clock, SETTLE), || {
            device
                .screen()
                .is_some_and(|s| !s.windows.iter().any(|w| w.package == name))
        });
        if !gone {
            return Err(Unsettled::App(AppUnsettled::WindowStayed {
                name: name.to_string(),
                secs: SETTLE.as_secs(),
            }));
        }
    }
    device.start(name, &activity)
}

#[cfg(test)]
#[path = "android_bring_back_tests.rs"]
mod tests;
