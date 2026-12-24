//! Why the app a runner's bring-up was asked to leave in front could not
//! be put there, each reason with what it was built from.

use smix_adb::{AdbError, LaunchError, NoAnswer};
use smix_simctl::DeviceControlError;

/// Why the named app could not be put in front. Cycling the runner fixes
/// none of these.
#[derive(Debug)]
pub enum AppUnsettled {
    /// Whether the app is installed could not be read.
    InstalledUnread(NoAnswer),
    /// The app is not installed on the device.
    NotInstalled {
        /// The app.
        name: String,
        /// The device.
        serial: String,
        /// What the launcher lookup's queries answered, when it was the
        /// lookup that found the app gone; `None` from the install check.
        readings: Option<String>,
    },
    /// The app's launcher activity could not be looked up.
    LauncherUnread(AdbError),
    /// The device has not been unlocked since it booted.
    UserLocked {
        /// The device.
        serial: String,
        /// The app.
        name: String,
    },
    /// The device's user is not unlocked yet, and whether a credential is
    /// set was not read.
    LockUnread(DeviceControlError),
    /// The app is installed and has no launcher activity.
    NoLauncher {
        /// The app.
        name: String,
        /// The device.
        serial: String,
        /// Which query got which answer, with its exit: a package manager
        /// still starting can answer the same.
        readings: String,
    },
    /// The app is installed, and the package manager described it in a
    /// dump with no activity resolver table: whether it has a launcher
    /// activity was not read.
    LauncherTableAbsent {
        /// The app.
        name: String,
        /// The device.
        serial: String,
        /// Which query got which answer, with its exit.
        readings: String,
    },
    /// The device has not finished starting.
    Starting(DeviceControlError),
    /// The app's running instance was not stopped before the relaunch.
    NotStopped(NoAnswer),
    /// The stopped app's window was still listed when the wait ended.
    WindowStayed {
        /// The app.
        name: String,
        /// How long was waited, in seconds.
        secs: u64,
    },
    /// The launcher activity was not started.
    NotStarted(LaunchError),
    /// The app was started and another one is in front.
    OtherInFront {
        /// The app.
        name: String,
        /// What is in front, when anything is.
        was: Option<String>,
    },
    /// The app was started and did not become the resumed activity.
    NotInFront {
        /// The app.
        name: String,
        /// How long was waited, in seconds.
        secs: u64,
        /// What the device said was resumed when the wait ended.
        now: Option<String>,
    },
}

impl std::fmt::Display for AppUnsettled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppUnsettled::InstalledUnread(e) | AppUnsettled::NotStopped(e) => write!(f, "{e}"),
            AppUnsettled::NotInstalled {
                name,
                serial,
                readings,
            } => {
                write!(
                    f,
                    "{name} is not installed on {serial}. Install it first: smix sim install \
                     --device {serial} <path-to.apk>"
                )?;
                match readings {
                    Some(readings) => write!(f, " What was read: {readings}"),
                    None => Ok(()),
                }
            }
            AppUnsettled::LauncherUnread(e) => write!(f, "{e}"),
            AppUnsettled::UserLocked { serial, name } => write!(
                f,
                "{serial} is locked — its PIN has not been entered since it booted, and {name} cannot start until it is"
            ),
            AppUnsettled::NoLauncher {
                name,
                serial,
                readings,
            } => write!(
                f,
                "{name} is installed on {serial} and has no launcher activity to start. \
                 What was read: {readings}"
            ),
            AppUnsettled::LauncherTableAbsent {
                name,
                serial,
                readings,
            } => write!(
                f,
                "{name} is installed on {serial}, and the package manager described it in a \
                 dump with no `Activity Resolver Table:` section, so whether it has a launcher \
                 activity to start was not read. What was read: {readings}"
            ),
            AppUnsettled::Starting(e) | AppUnsettled::LockUnread(e) => write!(f, "{e}"),
            AppUnsettled::WindowStayed { name, secs } => write!(
                f,
                "{name} was stopped and its window was still listed {secs}s later"
            ),
            AppUnsettled::NotStarted(e) => write!(f, "{e}"),
            AppUnsettled::OtherInFront { name, was } => write!(
                f,
                "{name} was started and {} is in front instead",
                was.as_deref().unwrap_or("nothing")
            ),
            AppUnsettled::NotInFront { name, secs, now } => write!(
                f,
                "{name} was started and is not the resumed activity {secs}s later — {} is",
                now.as_deref().unwrap_or("nothing")
            ),
        }
    }
}

impl std::error::Error for AppUnsettled {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_the_lookup_found_gone_says_what_was_read_and_the_install_check_does_not() {
        let gone = |readings| AppUnsettled::NotInstalled {
            name: "example.app".into(),
            serial: "emulator-6620".into(),
            readings,
        };
        let said = gone(Some(
            "dumpsys package exit 0: Unable to find package".into(),
        ))
        .to_string();
        assert!(
            said.ends_with(" What was read: dumpsys package exit 0: Unable to find package"),
            "{said}"
        );
        let plain = gone(None).to_string();
        assert!(plain.ends_with("<path-to.apk>"), "{plain}");
        assert!(!plain.contains("What was read"), "{plain}");
    }
}
