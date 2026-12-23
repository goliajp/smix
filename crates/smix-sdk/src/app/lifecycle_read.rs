//! Reading back a launch and a stop: whether the app expected in front is
//! there, and whether a stopped app has ended.
//!
//! One function each, [`launched`] and [`stopped`], which every front door
//! calls. The result keeps everything that was read beside the verdict, so a
//! read that judged nothing still says what it saw and how long it looked.
//!
//! Where the user, the display or the owner of a task cannot be told, the
//! answer is unread, never a failure: a wrong failure is worse than a wrong
//! unread.

use std::time::Duration;

use async_trait::async_trait;
use smix_driver::looked::Unverified;
use smix_runner_client::HttpRunnerClient;
use smix_runner_wire::Windows;
use smix_selector_resolver::failure::ExpectationFailure;
use smix_simctl::registry::DeviceKind;

mod android;
mod device;
mod ios;
mod stopped;
pub use device::DeviceReads;
pub use smix_runner_client::AppLaunched;

/// Whether the launch saw the app draw its first frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drew {
    /// `am start -W` said the activity drew.
    Drawn,
    /// The launch did not say, or stopped waiting before a frame.
    NotConfirmed,
}

impl Drew {
    /// What a launch's report of its first frame says; `None`, a launch
    /// that reported none, is not confirmed.
    #[must_use]
    pub fn of(launched: Option<&smix_adb::Launched>) -> Self {
        match launched {
            Some(smix_adb::Launched::Drew { .. }) => Self::Drawn,
            Some(smix_adb::Launched::NotDrawn { .. } | smix_adb::Launched::StillWaiting) | None => {
                Self::NotConfirmed
            }
        }
    }
}

/// What a read is about.
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    /// The device's UDID or serial.
    pub device: &'a str,
    /// What kind of device it is.
    pub kind: DeviceKind,
    /// The app that was launched or stopped.
    pub launched: &'a str,
    /// The app expected in front after the launch: the launched one unless
    /// it hands over to another.
    pub front: &'a str,
    /// Whether the launch drew.
    pub drew: Drew,
    /// The device's runner, when one is there to ask.
    pub runner: Option<&'a HttpRunnerClient>,
}

impl<'a> Asked<'a> {
    /// A read of `app` on `device`, expected in front itself, with a draw
    /// not confirmed.
    #[must_use]
    pub fn of(
        device: &'a str,
        kind: DeviceKind,
        app: &'a str,
        runner: Option<&'a HttpRunnerClient>,
    ) -> Self {
        Self {
            device,
            kind,
            launched: app,
            front: app,
            drew: Drew::NotConfirmed,
            runner,
        }
    }

    /// The same read, with `front` expected in front.
    #[must_use]
    pub fn in_front(self, front: &'a str) -> Self {
        Self { front, ..self }
    }

    /// The same read, with what the launch said of its first frame.
    #[must_use]
    pub fn drew(self, drew: Drew) -> Self {
        Self { drew, ..self }
    }

    /// Whether another app than the launched one is expected in front.
    fn hands_over(&self) -> bool {
        self.front != self.launched
    }
}

/// What XCUITest was asked about the front, and what it said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// The runner answered.
    Said(AppLaunched),
    /// It was not asked, or gave no word: why.
    NotAsked(String),
}

/// What the reads ask the device. [`DeviceReads`] asks the real one.
#[async_trait]
pub trait LifecycleReads: Send + Sync {
    /// `dumpsys activity activities` as printed.
    async fn activity_dump(&self, serial: &str) -> Result<String, String>;
    /// The runner's window list.
    async fn windows(&self, runner: &HttpRunnerClient) -> Result<Windows, String>;
    /// The Android user in front; `None` when what was printed is not one.
    async fn current_user(&self, serial: &str) -> Result<Option<u32>, String>;
    /// The pids of the processes named `app`.
    async fn pids(&self, serial: &str, app: &str) -> Result<Vec<u32>, String>;
    /// The names of the processes that start with `prefix`.
    async fn processes_named(&self, serial: &str, prefix: &str) -> Result<Vec<String>, String>;
    /// The Android user the process `pid` runs for.
    async fn user_of(&self, serial: &str, pid: u32) -> Result<Option<u32>, String>;
    /// Whether the simulator's launchd lists a process of `app`.
    async fn has_process(&self, udid: &str, app: &str) -> Result<bool, String>;
    /// XCUITest's word for `front`, or for `launched` when `front` is
    /// `None`, after the host launched `launched`.
    async fn xcuitest_sees(
        &self,
        runner: &HttpRunnerClient,
        launched: &str,
        front: Option<&str>,
    ) -> Seen;
    /// Start `app` on the simulator with `env` in its environment: the one
    /// act of a launch the device control has no method for.
    async fn launch_with_environment(
        &self,
        udid: &str,
        app: &str,
        args: &[String],
        env: &[(String, String)],
    ) -> Result<(), ExpectationFailure>;
}

/// What a launch read came to, with everything it read.
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchRead {
    /// `Ok` when the app expected in front was read in front.
    pub verdict: Result<(), Unverified>,
    /// The launched app, when a read said it has a process.
    pub running: Option<String>,
    /// The app read in front at the last look, when one was named.
    pub front: Option<String>,
    /// The reads that were made, in the order they decide.
    pub read_through: Vec<&'static str>,
    /// The package of an activity over the app in front, in its task.
    pub over: Option<String>,
    /// From the first look to the end of the last.
    pub took: Duration,
    /// Whether a verdict of `Ok` was read once and can be undone after it.
    pub read_once: bool,
}

impl LaunchRead {
    /// Each thing the read told, whatever the verdict: `running`, `front`,
    /// `readThrough` (the reads made, joined with ", ") and `over`.
    #[must_use]
    pub fn told(&self) -> serde_json::Map<String, serde_json::Value> {
        let read_through = (!self.read_through.is_empty()).then(|| self.read_through.join(", "));
        [
            ("running", self.running.clone()),
            ("front", self.front.clone()),
            ("readThrough", read_through),
            ("over", self.over.clone()),
        ]
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_owned(), value?.into())))
        .collect()
    }
}

/// A launch that was made, with what it was read back as.
#[derive(Debug, Clone, PartialEq)]
pub struct Launched {
    /// What the launch left to say, in the order it was said.
    pub warnings: Vec<String>,
    /// The launch read.
    pub read: LaunchRead,
}

/// What a stop read came to.
#[derive(Debug, Clone, PartialEq)]
pub struct StopRead {
    /// `Ok` when the app was read gone.
    pub verdict: Result<(), Unverified>,
    /// The read that was made.
    pub read_through: &'static str,
    /// From the first look to the end of the last.
    pub took: Duration,
    /// Whether a verdict of `Ok` was read once and can be undone after it.
    pub read_once: bool,
}

/// A stop read as not done, as the failure of what it was part of.
pub(crate) fn stop_failed(bundle_id: &str, not: &Unverified) -> ExpectationFailure {
    let mut failure = ExpectationFailure::new(smix_selector_resolver::failure::FailureInit {
        code: Some(smix_error::FailureCode::AssertionFailed),
        message: format!("stopping {bundle_id}: {}", not.why()),
        ..smix_selector_resolver::failure::FailureInit::caused_by(
            not.whose().unwrap_or(smix_error::Cause::Unknown),
        )
    });
    if let Some(read) = not.read() {
        failure.read = Some(read.clone());
    }
    failure
}

/// Read whether the app expected in front is in front after a launch.
pub async fn launched(asked: &Asked<'_>) -> LaunchRead {
    launched_with(asked, &DeviceReads).await
}

/// [`launched`] through `reads`.
pub async fn launched_with(asked: &Asked<'_>, reads: &dyn LifecycleReads) -> LaunchRead {
    match asked.kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => ios::launched(asked, reads).await,
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => android::launched(asked, reads).await,
    }
}

/// Read whether a stopped app has ended. A physical iPhone is read by its
/// runner when it ends the app, not here: it answers unread.
pub async fn stopped(asked: &Asked<'_>) -> StopRead {
    stopped_with(asked, &DeviceReads).await
}

/// [`stopped`] through `reads`.
pub async fn stopped_with(asked: &Asked<'_>, reads: &dyn LifecycleReads) -> StopRead {
    stopped::stopped(asked, reads).await
}

#[cfg(test)]
mod tests;
