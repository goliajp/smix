//! What putting the screen right reads from the device and does to it, and
//! the clock it waits on: adb and the runner's port on a real bring-up, a
//! stand-in screen and a clock that moves only when it is slept on in a
//! test, so a test reads the whole wait without sitting it out.

use std::time::{Duration, Instant};

use super::Unsettled;
use crate::android_foreground::{Screen, parse_windows};
use crate::android_screen_state::ScreenState;
use crate::app_unsettled::AppUnsettled;
use crate::runner_android::{get_body, resumed_package};

/// The clock a settle reads and waits on.
pub(crate) trait Clock {
    fn now(&self) -> Instant;
    fn sleep(&self, time: Duration);
}

/// The system's clock.
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// A clock that stands still until it is slept on, for a test that reads a
/// wait without sitting it out.
#[cfg(test)]
pub(crate) struct Paused(std::cell::Cell<Instant>);

#[cfg(test)]
impl Paused {
    pub(crate) fn at(start: Instant) -> Self {
        Self(std::cell::Cell::new(start))
    }
}

#[cfg(test)]
impl Clock for Paused {
    fn now(&self) -> Instant {
        self.0.get()
    }

    fn sleep(&self, time: Duration) {
        self.0.set(self.0.get() + time);
    }
}

/// When a wait on `clock` ends. A "not yet" ends it once a look that began
/// at or after the end still says so; judged by when the look began, as
/// `smix_adb::wait::Deadline` judges it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Deadline(Instant);

impl Deadline {
    pub(crate) fn after(clock: &impl Clock, within: Duration) -> Self {
        Self(clock.now() + within)
    }

    pub(crate) fn passed_by(self, look: Instant) -> bool {
        look >= self.0
    }
}

/// The device a settle reads and acts on.
pub(crate) trait Device {
    /// The runner's windows and the platform's resumed activity, or `None`
    /// when the runner cannot be asked.
    fn screen(&mut self) -> Option<Screen>;
    /// The package the platform says is resumed.
    fn resumed(&mut self) -> Option<String>;
    /// Ask System UI to put the notification shade away; what adb said
    /// when it could not.
    fn collapse_shade(&mut self) -> Result<(), String>;
    /// The launcher activity of `name`, read once it is known to be
    /// installed.
    fn launcher(&mut self, name: &str) -> Result<String, Unsettled>;
    /// Stop the running instance of `name`.
    fn force_stop(&mut self, name: &str) -> Result<(), Unsettled>;
    /// Start `activity` of `name`.
    fn start(&mut self, name: &str, activity: &str) -> Result<(), Unsettled>;
    /// What the device says of its display, lock screen and focus.
    fn screen_state(&mut self) -> ScreenState;
}

/// A device through adb, with its runner on `port` of this host.
pub(crate) struct Adb<'a> {
    pub(crate) serial: &'a str,
    pub(crate) port: u16,
}

impl Device for Adb<'_> {
    fn screen(&mut self) -> Option<Screen> {
        smix_lease::reach::allowed(self.serial).ok()?;
        let windows = parse_windows(&get_body(self.port, "/windows").ok()?)?;
        Some(Screen {
            resumed: resumed_package(self.serial),
            windows,
        })
    }

    fn resumed(&mut self) -> Option<String> {
        resumed_package(self.serial)
    }

    fn collapse_shade(&mut self) -> Result<(), String> {
        smix_adb::screen_state::collapse_shade(self.serial).map_err(|e| e.to_string())
    }

    fn launcher(&mut self, name: &str) -> Result<String, Unsettled> {
        launcher(self.serial, name)
    }

    fn force_stop(&mut self, name: &str) -> Result<(), Unsettled> {
        smix_adb::packages::force_stop(self.serial, name)
            .map_err(|e| Unsettled::App(AppUnsettled::NotStopped(e)))
    }

    fn start(&mut self, name: &str, activity: &str) -> Result<(), Unsettled> {
        smix_adb::start_launcher_activity(self.serial, name, activity)
            .map_err(|e| Unsettled::App(AppUnsettled::NotStarted(e)))
    }

    fn screen_state(&mut self) -> ScreenState {
        crate::android_screen_state::read(self.serial)
    }
}

/// The launcher activity of `name` on `serial`, or why it cannot be
/// started from one.
pub(super) fn launcher(serial: &str, name: &str) -> Result<String, Unsettled> {
    let not_installed = |readings: Option<String>| {
        Unsettled::App(AppUnsettled::NotInstalled {
            name: name.to_string(),
            serial: serial.to_string(),
            readings,
        })
    };
    let installed = smix_adb::packages::installed(serial, name)
        .map_err(|e| Unsettled::App(AppUnsettled::InstalledUnread(e)))?;
    if !installed {
        return Err(not_installed(None));
    }
    match smix_adb::lookup_launcher(serial, name)
        .map_err(|error| Unsettled::App(AppUnsettled::LauncherUnread(error)))?
    {
        smix_adb::Launcher::Activity(activity) => Ok(activity),
        smix_adb::Launcher::UserLocked => Err(Unsettled::App(AppUnsettled::UserLocked {
            serial: serial.to_string(),
            name: name.to_string(),
        })),
        smix_adb::Launcher::LockUnread(readings) => Err(Unsettled::App(AppUnsettled::LockUnread(
            smix_simctl::DeviceControlError::LockUnread {
                bundle_id: name.to_string(),
                udid: serial.to_string(),
                readings: smix_adb::Reading::said(&readings),
            },
        ))),
        smix_adb::Launcher::Missing(readings) => Err(Unsettled::App(AppUnsettled::NoLauncher {
            name: name.to_string(),
            serial: serial.to_string(),
            readings: smix_adb::Reading::said(&readings),
        })),
        smix_adb::Launcher::TableAbsent(readings) => {
            Err(Unsettled::App(AppUnsettled::LauncherTableAbsent {
                name: name.to_string(),
                serial: serial.to_string(),
                readings: smix_adb::Reading::said(&readings),
            }))
        }
        // uninstalled between the check above and the lookup
        smix_adb::Launcher::NotInstalled(readings) => {
            Err(not_installed(Some(smix_adb::Reading::said(&readings))))
        }
        smix_adb::Launcher::NotStarted(readings) => Err(Unsettled::App(AppUnsettled::Starting(
            smix_simctl::DeviceControlError::DeviceStarting {
                bundle_id: name.to_string(),
                udid: serial.to_string(),
                readings: smix_adb::Reading::said(&readings),
            },
        ))),
    }
}
