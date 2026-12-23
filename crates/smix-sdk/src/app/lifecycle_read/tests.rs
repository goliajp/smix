//! The reads through a stand-in device whose answers are written as what it
//! reads at each moment after the read began, on tokio's paused clock.

use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use smix_runner_client::{AppLaunched, HttpRunnerClient};
use smix_runner_wire::{Window, Windows};
use smix_selector_resolver::failure::ExpectationFailure;
use tokio::time::Instant;

use super::{LifecycleReads, Seen};

mod android;
mod app;
mod ios;
mod launch_cases;
mod stop;

pub(crate) const APP: &str = "dev.smix.fixture";
pub(crate) const OTHER: &str = "com.android.settings";
pub(crate) const LAUNCHER: &str = "com.android.launcher3";

type At<T> = Box<dyn Fn(Duration) -> T + Send + Sync>;
/// An answer for an app at a moment.
type OfAt<T> = Box<dyn Fn(&str, Duration) -> T + Send + Sync>;

/// A device that answers each read from the time since it was made.
pub(crate) struct StandIn {
    began: Instant,
    pub(crate) dump: At<Result<String, String>>,
    pub(crate) windows: At<Result<Windows, String>>,
    pub(crate) user: Result<Option<u32>, String>,
    pub(crate) pids: OfAt<Result<Vec<u32>, String>>,
    pub(crate) names: Result<Vec<String>, String>,
    pub(crate) user_of: Result<Option<u32>, String>,
    pub(crate) process: OfAt<Result<bool, String>>,
    /// How long one launchd look takes.
    pub(crate) process_takes: Duration,
    /// How long XCUITest takes to answer, and what it answers.
    pub(crate) seen: (Duration, Seen),
    /// Every read and act, with when it was asked, in order.
    pub(crate) calls: Mutex<Vec<(String, Duration)>>,
}

impl StandIn {
    pub(crate) fn new() -> Self {
        Self {
            began: Instant::now(),
            dump: Box::new(|_| Ok(resumed(APP))),
            windows: Box::new(|_| Ok(windows_of(APP))),
            user: Ok(Some(0)),
            pids: Box::new(|_, _| Ok(Vec::new())),
            names: Ok(Vec::new()),
            user_of: Ok(Some(0)),
            process: Box::new(|_, _| Ok(true)),
            process_takes: Duration::ZERO,
            seen: (Duration::ZERO, said("running-foreground", None)),
            calls: Mutex::default(),
        }
    }

    fn at(&self) -> Duration {
        self.began.elapsed()
    }

    fn record(&self, call: impl Into<String>) {
        let at = self.at();
        self.calls.lock().unwrap().push((call.into(), at));
    }

    /// The calls' names, in order.
    pub(crate) fn names(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|(c, _)| c.clone())
            .collect()
    }

    pub(crate) fn count(&self, call: &str) -> usize {
        self.names().iter().filter(|c| *c == call).count()
    }
}

/// A dump whose display-level resumed activity is `package`'s, in task 23
/// for its own app and 24 for another.
pub(crate) fn resumed(package: &str) -> String {
    let task = if package == APP { 23 } else { 24 };
    format!(
        "ACTIVITY MANAGER ACTIVITIES (dumpsys activity activities)\n\
         Display #0 (activities from top to bottom):\n\
         \x20 ResumedActivity: ActivityRecord{{91f u0 {package}/.Main t{task}}}\n"
    )
}

/// A dump in the shape API 36 prints a task in: `package` resumed in task
/// `task`, whose root activity is `owner`'s.
pub(crate) fn resumed_in_task(package: &str, task: u32, owner: &str) -> String {
    let over = if package == owner {
        String::new()
    } else {
        format!(
            "    * Hist  #1: ActivityRecord{{2346 u0 {package}/.Main t{task}}}\n\
             \x20     packageName={package} processName={package}\n\
             \x20     rootOfTask=false task=Task{{64c8ad4 #{task} type=standard A=10250:{owner}}}\n"
        )
    };
    let top = if package == owner { "1226" } else { "2346" };
    let activity = if package == owner {
        ".MainActivity"
    } else {
        ".Main"
    };
    format!(
        "ACTIVITY MANAGER ACTIVITIES (dumpsys activity activities)\n\
         Display #0 (activities from top to bottom):\n\
         \x20 * Task{{64c8ad4 #{task} type=standard A=10250:{owner} U=0 visible=true sz=2}}\n\
         {over}\
         \x20   * Hist  #0: ActivityRecord{{1226 u0 {owner}/.MainActivity t{task}}}\n\
         \x20     packageName={owner} processName={owner}\n\
         \x20     rootOfTask=true task=Task{{64c8ad4 #{task} type=standard A=10250:{owner}}}\n\
         \n\
         \x20 ResumedActivity: ActivityRecord{{{top} u0 {package}/{activity} t{task}}}\n"
    )
}

pub(crate) fn resumed_null() -> String {
    "ACTIVITY MANAGER ACTIVITIES (dumpsys activity activities)\n  ResumedActivity: null\n".into()
}

pub(crate) fn windows_of(package: &str) -> Windows {
    Windows {
        windows: vec![Window {
            kind: smix_runner_wire::windows::APPLICATION,
            package: package.into(),
            readable: true,
            focused: true,
        }],
    }
}

pub(crate) fn said(seen: &str, of: Option<&str>) -> Seen {
    Seen::Said(AppLaunched {
        seen: seen.into(),
        of: of.map(str::to_owned),
    })
}

/// A client nothing is asked of: the stand-in answers for the runner. Its
/// port is one this test binds and never answers on.
pub(crate) fn runner() -> HttpRunnerClient {
    static SILENT: std::sync::OnceLock<std::net::TcpListener> = std::sync::OnceLock::new();
    let silent = SILENT.get_or_init(|| std::net::TcpListener::bind("127.0.0.1:0").unwrap());
    let port = silent.local_addr().unwrap().port();
    HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"))
}

#[async_trait]
impl LifecycleReads for StandIn {
    async fn activity_dump(&self, _serial: &str) -> Result<String, String> {
        self.record("dump");
        (self.dump)(self.at())
    }

    async fn windows(&self, _runner: &HttpRunnerClient) -> Result<Windows, String> {
        self.record("windows");
        (self.windows)(self.at())
    }

    async fn current_user(&self, _serial: &str) -> Result<Option<u32>, String> {
        self.record("current-user");
        self.user.clone()
    }

    async fn pids(&self, _serial: &str, app: &str) -> Result<Vec<u32>, String> {
        self.record(format!("pidof {app}"));
        (self.pids)(app, self.at())
    }

    async fn processes_named(&self, _serial: &str, prefix: &str) -> Result<Vec<String>, String> {
        self.record(format!("ps {prefix}"));
        self.names.clone()
    }

    async fn user_of(&self, _serial: &str, pid: u32) -> Result<Option<u32>, String> {
        self.record(format!("user of {pid}"));
        self.user_of.clone()
    }

    async fn has_process(&self, _udid: &str, app: &str) -> Result<bool, String> {
        self.record(format!("launchd {app}"));
        tokio::time::sleep(self.process_takes).await;
        (self.process)(app, self.at())
    }

    async fn xcuitest_sees(
        &self,
        _runner: &HttpRunnerClient,
        launched: &str,
        front: Option<&str>,
    ) -> Seen {
        self.record(format!("xcuitest {launched} front {front:?}"));
        tokio::time::sleep(self.seen.0).await;
        let seen = self.seen.1.clone();
        self.record("xcuitest answered");
        seen
    }

    async fn launch_with_environment(
        &self,
        _udid: &str,
        app: &str,
        _args: &[String],
        _env: &[(String, String)],
    ) -> Result<(), ExpectationFailure> {
        self.record(format!("launch {app} with env"));
        Ok(())
    }
}
