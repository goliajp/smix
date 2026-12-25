use super::*;

mod recording_left;
use recording_left::recording_left;

/// Failure variants for a device-control invocation.
///
/// `DeviceControl` is one trait across iOS and Android, and this is its error
/// type — `AndroidDeviceControl` raises it as much as the simctl path does.
/// The messages name the command that actually ran rather than assuming
/// simctl, so an Android failure does not send the reader to the wrong
/// toolchain by claiming to come from `xcrun simctl`.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum DeviceControlError {
    /// Failed to spawn the device-control process (PATH lookup / fork failure).
    #[error("spawn failed: {0}")]
    Spawn(#[source] io::Error),
    /// The device may not be sent anything now, so the tool was not run.
    #[error("{0}")]
    Refused(smix_lease::reach::Refused),
    /// The bundle is not installed on the device. `simctl
    /// get_app_container` exiting non-zero is the canonical signal —
    /// surfaced as its own variant because "run a flow whose appId
    /// names an app you have not installed yet" is the single most
    /// common first-run mistake, and it used to read as a bare
    /// subprocess error.
    #[error(
        "app {bundle_id} is not installed on {udid} — install it \
         (`smix sim install --device <device> /path/to/YourApp.app`) or check the \
         flow's `appId:` matches what is actually installed{}",
        .readings.as_ref().map_or_else(String::new, |r| format!(". What was read: {r}"))
    )]
    AppNotInstalled {
        /// The bundle the caller asked about.
        bundle_id: String,
        /// The device it is missing from.
        udid: String,
        /// Which query got which answer, when the verdict was read from
        /// device queries (since smix 27.0.0).
        readings: Option<String>,
    },
    /// An Android device whose user is still locked: a PIN, pattern or
    /// password is set and has not been entered since it booted, and until
    /// it is, an app that is not direct-boot aware cannot start.
    #[error(
        "{udid} is locked — its PIN, pattern or password has not been entered \
         since it booted, and {bundle_id} cannot start until it is"
    )]
    DeviceLocked {
        /// The app that was to start.
        bundle_id: String,
        /// The locked device.
        udid: String,
    },
    /// An Android device that has booted, whose user is not unlocked yet and
    /// that did not say whether a PIN, pattern or password is set: one still
    /// starting without a credential and one waiting for its credential
    /// answer alike.
    #[error(
        "how {bundle_id} is started on {udid} could not be read, because the device's user \
         is not unlocked yet. A device without a PIN, pattern or password unlocks its user \
         by itself while it finishes starting, and one with a credential waits for it; \
         whether one is set was not read: {readings}. Run the command again; if it stays \
         so, look at the screen for a lock screen"
    )]
    LockUnread {
        /// The app that was to start.
        bundle_id: String,
        /// The device.
        udid: String,
        /// Which query got which answer.
        readings: String,
    },
    /// An Android device whose system has not finished starting: a command
    /// exited for want of a system service every booted device has, and did
    /// nothing.
    ///
    /// Since smix 27.0.0.
    #[error("{said}")]
    ServiceNotUp {
        /// The device that is starting.
        udid: String,
        /// The device, the command and what it answered, as a sentence.
        said: String,
    },
    /// An Android device whose system has not finished starting: the
    /// services that say how an app is started did not answer about it,
    /// the user is still being unlocked, or is locked with no credential
    /// to enter. Not a locked device and not an
    /// app without a launcher, which is what the same answers used to be
    /// read as.
    #[error(
        "{udid} has not finished starting, so how {bundle_id} is started could not be \
         read: {readings}. These answers come from a device still booting or from one \
         whose system is restarting; which of the two was not read. Run the command \
         again once it has booted; `smix sim boot --device {udid}` waits for an \
         emulator adb lists"
    )]
    DeviceStarting {
        /// The app that was to start.
        bundle_id: String,
        /// The device that is starting.
        udid: String,
        /// Which query got which answer.
        readings: String,
    },
    /// The package has no activity a launcher starts, by the answers said.
    #[error(
        "{bundle_id} on {udid} has no MAIN activity in LAUNCHER or LEANBACK_LAUNCHER \
         — name the one to start with `activity:` in the flow's apps config. \
         What was read: {readings}"
    )]
    NoLauncher {
        /// The package.
        bundle_id: String,
        /// The device it is installed on.
        udid: String,
        /// Which query got which answer, with its exit (since smix 27.0.0).
        readings: String,
    },
    /// The package manager described the package in a dump with no
    /// activity resolver table, so whether it has a launcher was not read.
    #[error(
        "{bundle_id} on {udid} was described by the package manager in a dump with no \
         `Activity Resolver Table:` section, so whether it has a MAIN activity in LAUNCHER \
         or LEANBACK_LAUNCHER was not read. Run the command again; if the section stays \
         absent, name the activity to start with `activity:` in the flow's apps config. \
         What was read: {readings}"
    )]
    LauncherTableAbsent {
        /// The package.
        bundle_id: String,
        /// The device it is installed on.
        udid: String,
        /// Which query got which answer, with its exit.
        readings: String,
    },
    /// The device-control command exited non-zero.
    ///
    /// Carries the full `argv` and `wall_ms` so the `Display` impl
    /// surfaces every argument needed to reproduce the failure or file
    /// a precise upstream bug — the subcommand name alone (e.g.
    /// `"spawn"`) does not say which binary or paths were touched.
    #[error("{} exited {code} ({wall_ms}ms): {stderr}", .argv.join(" "))]
    NonZeroExit {
        /// Subcommand name (e.g. `"boot"`, `"launch"`).
        subcommand: String,
        /// The full command as invoked, binary first — `["xcrun", "simctl",
        /// "boot", …]` or `["adb", …]`: the type serves both platforms, so
        /// the binary is data, not part of the message. Since smix 1.0.7.
        argv: Vec<String>,
        /// Exit code from `xcrun simctl`.
        code: i32,
        /// Captured stderr (truncated for log-friendliness).
        stderr: String,
        /// Wall-clock milliseconds the invocation ran before failing.
        ///
        /// Since smix 1.0.7.
        wall_ms: u64,
    },
    /// `xcrun simctl <sub>` exited 0 but stdout didn't match the expected shape.
    #[error("{subcommand} returned malformed output: {detail}")]
    Malformed {
        /// Subcommand name.
        subcommand: String,
        /// Parser-side detail.
        detail: String,
    },
    /// `xcrun simctl list devices` exited non-zero, so there is no list to
    /// read. Its message keeps the words this failure printed when it was
    /// reported as [`Self::Malformed`], since scripts match on them.
    ///
    /// Since smix 27.0.0.
    #[error("{subcommand} returned malformed output: {stderr}")]
    ListExited {
        /// Subcommand name.
        subcommand: String,
        /// The exit code, or `None` when a signal ended the process.
        code: Option<i32>,
        /// What the tool wrote to stderr, trimmed.
        stderr: String,
    },
    /// The command exited 0, and reading the device back shows it did not
    /// do what it was asked to.
    #[error("{subcommand} exited 0, but {detail}")]
    NotApplied {
        /// The command, as a reader would retype it.
        subcommand: String,
        /// What the device says instead, in its own words.
        detail: String,
    },
    /// What was asked is something this kind of device cannot be told, and
    /// it was refused before anything was sent.
    ///
    /// Since smix 27.0.0.
    #[error("{why}")]
    NotForThisKind {
        /// The refusal, naming what was asked and why this device has
        /// nothing to take it.
        why: String,
    },
    /// A physical device has not been opted in to what was asked, and it
    /// was refused before anything was sent.
    ///
    /// Since smix 27.0.0.
    #[error("{why}")]
    OptInMissing {
        /// What was asked.
        action: String,
        /// The device, as it was addressed.
        device: String,
        /// The refusal, naming the command that lifts it.
        why: String,
    },
    /// Whether a physical device has been opted in to what was asked could
    /// not be read, so it was refused before anything was sent.
    ///
    /// Since smix 27.0.0.
    #[error(
        "whether {device} allows destructive actions could not be read from the device \
         registry ({why}), and a physical device is left alone until that is known.\n\
         Refused before anything was sent to it: {action}"
    )]
    OptInUnread {
        /// What was asked.
        action: String,
        /// The device, as it was addressed.
        device: String,
        /// What stopped the reading.
        why: String,
    },
    /// The lock button was not pressed: the simulator's keyboard, which
    /// SimulatorKit gives this process, was not reached or did not take it.
    ///
    /// Since smix 27.0.0.
    #[error("lock exited 1 (0ms): {source}")]
    LockButton {
        /// Why, as the keyboard said.
        source: crate::keyboard::KeyboardError,
    },
    /// A recording started and its recorder, a process of this machine,
    /// could not be written into the device's ledger: it ended first, the
    /// process table did not answer, or the ledger was not written. The
    /// recording was then stopped again, or stopping it failed.
    ///
    /// Since smix 27.0.0.
    #[error(
        "io recordVideo exited -1 (0ms): recording started but could not be written to the \
         ledger ({why}); {}",
        recording_left(.stopped, *.pid)
    )]
    RecordingNotInLedger {
        /// Why the ledger does not name the recorder.
        why: String,
        /// The recorder's pid, when the handle named one.
        pid: Option<u32>,
        /// Whether stopping the recording again worked; why not when not.
        stopped: Result<(), String>,
    },
    /// `xcrun simctl <sub>` did not complete within the deadline.
    #[error("{subcommand} timed out after {ms}ms")]
    Timeout {
        /// Subcommand name.
        subcommand: String,
        /// Deadline that was exceeded (milliseconds).
        ms: u64,
    },
    /// A fold was refused or did not show: the device cannot fold, the
    /// simulator's HID service could not be reached, or the panel the
    /// posture lights did not light.
    ///
    /// Since smix 20.1.0.
    #[error("{udid} could not be put {posture}: {detail}")]
    Posture {
        /// The simulator.
        udid: String,
        /// The posture asked for, by name.
        posture: &'static str,
        /// What went wrong, and what was seen.
        detail: String,
    },
    /// PosterBoard's store on the simulator could not be loaded and could
    /// not be removed for PosterBoard to write a new one, so booting would
    /// start PosterBoard crashing at every start.
    ///
    /// Since smix 20.2.0.
    #[error(
        "PosterBoard on {udid} cannot load its store ({broken}), and removing it failed: {source}"
    )]
    PosterStore {
        /// The simulator.
        udid: String,
        /// The configurations PosterBoard cannot load.
        broken: String,
        /// Why the removal failed.
        source: io::Error,
    },
    /// The screenshot pacer's circuit is open — a recent screenshot
    /// wall time exceeded the circuit threshold, or a screenshot
    /// failed. Callers should back off for `retry_after` and try
    /// again. See [`screenshot_pacer::ScreenshotPacer`].
    ///
    /// Since smix 1.0.4.
    #[error("screenshot pacer circuit open; retry after {retry_after:?}")]
    CaptureBackpressure {
        /// Suggested minimum delay before the next attempt.
        retry_after: Duration,
    },
}

impl From<io::Error> for DeviceControlError {
    fn from(e: io::Error) -> Self {
        match smix_lease::reach::Refused::of(&e) {
            Some(refused) => Self::Refused(refused.clone()),
            None => Self::Spawn(e),
        }
    }
}

impl DeviceControlError {
    /// Whether `simctl` could not be run because this machine has no
    /// `xcrun`: no simulators are here to list. Any other failure of the
    /// list leaves what it would have said unknown.
    #[must_use]
    pub fn no_xcrun(&self) -> bool {
        matches!(self, Self::Spawn(e) if e.kind() == io::ErrorKind::NotFound)
    }

    /// Synthetic `NonZeroExit` for callers translating a foreign
    /// subprocess error into `DeviceControlError` (e.g.
    /// AndroidDeviceControl adapting adb failures). Fills
    /// `argv = [subcommand]` + `wall_ms = 0`; when the caller has a
    /// real argv, prefer the struct literal.
    pub fn non_zero_exit(
        subcommand: impl Into<String>,
        code: i32,
        stderr: impl Into<String>,
    ) -> Self {
        let sub = subcommand.into();
        Self::NonZeroExit {
            argv: vec![sub.clone()],
            subcommand: sub,
            code,
            stderr: stderr.into(),
            wall_ms: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The typed error says the words the exit it replaced said, for a
    /// recording stopped again and for one whose stop failed.
    #[test]
    fn a_recording_the_ledger_does_not_name_keeps_its_words() {
        let lost = "recording started but could not be written to the ledger (pid 7 exited)";
        let cases = [
            (
                Ok(()),
                Some(7),
                format!("{lost}; stopped it again rather than leave one nobody finds"),
            ),
            (
                Err("it would not stop".to_string()),
                Some(7),
                format!("{lost}; stopping it failed: it would not stop; pid 7 still writes"),
            ),
            (
                Err("it would not stop".to_string()),
                None,
                format!(
                    "{lost}; stopping it failed: it would not stop; pid (unknown) still writes"
                ),
            ),
        ];
        let mut judged = 0;
        for (stopped, pid, said) in cases {
            let typed = DeviceControlError::RecordingNotInLedger {
                why: "pid 7 exited".into(),
                pid,
                stopped,
            };
            let before = DeviceControlError::non_zero_exit("io recordVideo", -1, said);
            assert_eq!(typed.to_string(), before.to_string());
            judged += 1;
        }
        assert_eq!(judged, 3);
    }
}
