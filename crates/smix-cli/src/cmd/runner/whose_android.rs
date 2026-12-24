//! Whose failure it is when an Android runner was not brought up: read
//! from the step that stopped it, never from the sentence.

use crate::CliError;
use smix_adb::{ForwardError, InstallError, LaunchError};
use smix_capsule::app_unsettled::AppUnsettled;
use smix_capsule::bring_up::BringUpError;
use smix_capsule::runner_android::{
    AndroidUpError, ApkError, BuildError, EndedBecause, NoAppScreen, StartError, no_app_screen,
};
use smix_error::Cause;

/// A failed `runner up --platform android`; `registered` is whether the
/// device the caller named is in this machine's registry.
pub(crate) fn not_brought_up(e: BringUpError, registered: bool) -> CliError {
    use BringUpError as B;
    match e {
        B::Android(up) => not_up(up, registered),
        other @ (B::NoLedgers(_)
        | B::Held { .. }
        | B::HolderUnread(_)
        | B::NoRoom { .. }
        | B::Boot(_)
        | B::Fenced(_)
        | B::NotPrepared(_)
        | B::Runner(_)
        | B::Left { .. }) => super::whose_ios::not_brought_up(other, None),
    }
}

/// A bring-up on an Android device; `registered` is whether the device the
/// caller named is in this machine's registry.
pub(crate) fn not_up(e: AndroidUpError, registered: bool) -> CliError {
    use AndroidUpError as E;
    let said = e.to_string();
    let cause = match e {
        // adb does not start, or ran out of time; no place for ledgers;
        // another run holds the device, or whose it is did not read; another
        // device's runner has the port on this machine
        E::Adb(_) | E::ListNotRead { .. } | E::NoLedgers(_) | E::Held(_) | E::PortShared(_) => {
            Cause::Host
        }
        E::Refused { refused, .. } => smix_target::registration::refusal_cause(&refused),
        // a registered device adb does not list as ready
        E::NotListed { .. } if registered => Cause::Device,
        // a serial nobody registered, which adb does not list either
        E::NotListed { .. } => Cause::Flow,
        E::Fenced(fence) => return super::whose_ios::fenced(fence),
        E::Apk(apk) => return not_had(apk, said),
        E::App(app) => return not_in_front(app, said),
        // a window of another package holds the focus on the device; the
        // lock screen is up
        E::Covered { .. }
        | E::Unsettled {
            keyguard_showing: Some(true),
            ..
        } => Cause::Device,
        // the device says which app is in front and the runner's own
        // accessibility connection does not see it; replacing the runner
        // brings the view back, as with a runner that sees no app
        E::Behind { .. } => Cause::Smix,
        // the settle step saw no readable app window, and the lock screen
        // was read as not showing; it keeps nothing else, so a display that
        // is off or a system UI the shade cannot leave (the device) and a
        // runner whose accessibility connection serves no app window (smix)
        // read the same
        E::Unsettled {
            keyguard_showing: Some(false),
            ..
        } => {
            return CliError::unjudged(
                "whether the device's display is on, and whether the runner's accessibility connection serves the windows the device draws, which the settle step did not read",
                said,
            );
        }
        E::Unsettled {
            keyguard_showing: None,
            ..
        } => {
            return CliError::unjudged(
                "whether the lock screen is showing, which dumpsys window did not give",
                said,
            );
        }
        E::NotReplaced { error, .. } => return super::whose::adb_said_no([&error], said),
        E::Install(InstallError::NotRun(_) | InstallError::TimedOut { .. })
        | E::Forward {
            error: ForwardError::NotRun(_) | ForwardError::TimedOut { .. },
            ..
        } => Cause::Host,
        E::Install(InstallError::Refused { .. }) => {
            return CliError::unjudged(
                "a typed reason from adb or the device's package manager for the refused install",
                said,
            );
        }
        E::Forward {
            error: ForwardError::Refused { .. },
            ..
        } => {
            return CliError::unjudged("a typed reason from adb for the refused forward", said);
        }
        // a file of the workspace, adb, the device ledger of this machine,
        // or its process table asked about a process it just started
        E::Start(
            StartError::LogDir { .. }
            | StartError::Log { .. }
            | StartError::LogHandle(_)
            | StartError::Spawn(_)
            | StartError::Unwritable { .. }
            | StartError::Unreadable { .. },
        ) => Cause::Host,
        // the instrumentation ended before it answered; whether smix saw
        // that before or after it recorded the process is a race, and the
        // log decides either way
        E::Start(StartError::Exited { because, .. }) | E::Ended { because, .. } => {
            return ended(because, said);
        }
        E::NotHealthy { because, .. } => return not_healthy(because, said),
        E::NoApp { screen, .. } => match no_app_screen(&screen) {
            NoAppScreen::SystemUiDown
            | NoAppScreen::NotResponding(_)
            | NoAppScreen::Off(_)
            | NoAppScreen::Locked
            | NoAppScreen::Covered(_) => Cause::Device,
            // the display is on, unlocked and uncovered, and the runner's
            // own instrumentation serves no window
            NoAppScreen::OnAndUnlocked => Cause::Smix,
            NoAppScreen::Unread => {
                return CliError::unjudged(
                    "a read of the device's display and lock state, which dumpsys power and window did not give",
                    said,
                );
            }
        },
        // what was taken back is said after the failure; the failure decides
        E::TakenBack { error, .. } => {
            return super::whose_ios::reworded(&not_up(*error, registered), said);
        }
    };
    CliError::said(cause, said)
}

/// An instrumentation that ended before the runner answered, by the cause
/// its log names.
fn ended(because: EndedBecause, said: String) -> CliError {
    let cause = match because {
        // another UiAutomation client holds the accessibility connection
        EndedBecause::AnotherClient => Cause::Host,
        // the device's activity manager gave up on the starting process
        EndedBecause::DidNotAttach => Cause::Device,
        EndedBecause::Unrecognised => {
            return CliError::unjudged(
                "a cause smix recognises in the log of an instrumentation that ended before the runner answered, which names none",
                said,
            );
        }
        EndedBecause::Unread(_) => {
            return CliError::unjudged(
                "the log of an instrumentation that ended before the runner answered, which could not be read",
                said,
            );
        }
    };
    CliError::said(cause, said)
}

/// A runner whose server never answered `/health` in the time given, by
/// the cause its instrumentation's log names.
fn not_healthy(because: EndedBecause, said: String) -> CliError {
    let cause = match because {
        // another UiAutomation client, a tool run from this machine, holds
        // the accessibility connection the runner's server needs
        EndedBecause::AnotherClient => Cause::Host,
        // the device's activity manager gave up on the starting process
        EndedBecause::DidNotAttach => Cause::Device,
        EndedBecause::Unrecognised => {
            return CliError::unjudged(
                "a cause smix recognises in the log of an instrumentation whose server never answered /health within the timeout, which names none",
                said,
            );
        }
        EndedBecause::Unread(_) => {
            return CliError::unjudged(
                "the log of an instrumentation whose server never answered /health within the timeout, which could not be read",
                said,
            );
        }
    };
    CliError::said(cause, said)
}

/// The runner's APK that could not be had.
fn not_had(e: ApkError, said: String) -> CliError {
    let cause = match e {
        ApkError::Sources { error, .. } => return super::whose::sources(&error, said),
        // a file, directory or lock of this machine; no SDK on it; gradle
        // of this machine not started, or its answer of success with no APK
        ApkError::NotMarked { .. }
        | ApkError::NoMachineDir
        | ApkError::LockNotOpened { .. }
        | ApkError::LockNotWaited { .. }
        | ApkError::Build(
            BuildError::NoSdk { .. } | BuildError::NotStarted { .. } | BuildError::NoApk { .. },
        ) => Cause::Host,
        ApkError::Build(BuildError::Failed { .. }) => {
            return CliError::unjudged("a typed reason from gradle for the failed build", said);
        }
    };
    CliError::said(cause, said)
}

/// The app named with `--app` that could not be put in front.
fn not_in_front(e: AppUnsettled, said: String) -> CliError {
    use AppUnsettled as A;
    let cause = match e {
        A::InstalledUnread(e) | A::NotStopped(e) => {
            return super::whose::adb_said_no([&e], said);
        }
        A::LauncherUnread(e) => {
            return CliError::unjudged_unless(
                "a typed reason from adb for the failed launcher lookup",
                crate::error::adb_whose(&e),
                said,
            );
        }
        // the caller named an app the device does not have
        A::NotInstalled { .. } => Cause::Flow,
        // the device is locked since it booted, still starting, or one of the
        // two without saying which
        A::UserLocked { .. } | A::LockUnread(_) | A::Starting(_) => Cause::Device,
        // the app has no launcher activity, or it did not stay in front once
        // started
        A::NoLauncher { .. } | A::OtherInFront { .. } | A::NotInFront { .. } => Cause::App,
        // a dump without the activity table fits an app with no activities
        // as well as a cut-short answer of the package manager
        A::LauncherTableAbsent { .. } => {
            return CliError::unjudged(
                "an activity table in the package manager's dump of the app",
                said,
            );
        }
        // am force-stop ended the app; the window list still naming it is
        // the runner's view, as with a runner that does not see the app in
        // front
        A::WindowStayed { .. } => Cause::Smix,
        A::NotStarted(LaunchError::NotRun { .. } | LaunchError::TimedOut { .. }) => Cause::Host,
        A::NotStarted(LaunchError::Refused { .. }) => {
            return CliError::unjudged(
                "a typed reason from the device's activity manager for the refused start",
                said,
            );
        }
    };
    CliError::said(cause, said)
}

#[cfg(test)]
mod tests;
