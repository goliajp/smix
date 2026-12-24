//! The entries an `App` offers: how many reads each makes, a stop read as
//! not done before an environment relaunch, and `foreground` through the
//! real client against a stand-in runner.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use smix_driver::{AndroidDriver, SimctlDriver};
use smix_runner_client::HttpRunnerClient;
use smix_simctl::{DeviceControlError, SimctlClient};

use super::{APP, StandIn, runner};
use crate::device_control::{CrashReport, Frontmost};
use crate::{App, DeviceControl, FailureCode, LaunchAppOptions, Permission, PermissionAction};

/// A device control that writes each act down beside the reads, and says
/// the app runs once it has been launched.
struct Device {
    platform: smix_driver::Platform,
    simctl: SimctlClient,
    reads: Arc<StandIn>,
    launched: Arc<AtomicBool>,
}

/// An app this device does not start.
const DOES_NOT_START: &str = "com.example.no.launcher";

impl Device {
    fn act(&self, what: impl Into<String>) {
        self.reads
            .calls
            .lock()
            .unwrap()
            .push((what.into(), Duration::ZERO));
    }
}

#[async_trait::async_trait]
impl DeviceControl for Device {
    fn platform(&self) -> smix_driver::Platform {
        self.platform
    }
    fn is_physical(&self, _: &str) -> bool {
        false
    }
    // a simulator's device control is the one that has a simctl client
    fn as_ios_simctl(&self) -> Option<&SimctlClient> {
        (self.platform == smix_driver::Platform::Ios).then_some(&self.simctl)
    }
    async fn take_launched(&self, _: &str) -> Option<smix_adb::Launched> {
        Some(smix_adb::Launched::Drew {
            total_ms: Some(300),
        })
    }
    async fn launch(&self, _: &str, _: &str) -> Result<u32, DeviceControlError> {
        unreachable!()
    }
    async fn launch_with_args(
        &self,
        _: &str,
        app: &str,
        _: &[String],
        _: Option<&str>,
    ) -> Result<u32, DeviceControlError> {
        self.act(format!("launch {app}"));
        if app == DOES_NOT_START {
            return Err(DeviceControlError::Malformed {
                subcommand: "launch".into(),
                detail: "no launcher".into(),
            });
        }
        self.launched.store(true, Ordering::SeqCst);
        Ok(0)
    }
    async fn terminate(&self, _: &str, app: &str) -> Result<(), DeviceControlError> {
        self.act(format!("terminate {app}"));
        Ok(())
    }
    async fn install(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn uninstall(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn keychain_reset(&self, _: &str) -> Result<(), DeviceControlError> {
        self.act("keychain reset");
        Ok(())
    }
    async fn privacy_reset_all(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        self.act("privacy reset");
        Ok(())
    }
    async fn clear_app_sandbox(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        self.act("clear sandbox");
        Ok(())
    }
    async fn open_url(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn send_push(&self, _: &str, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn screenshot(&self, _: &str) -> Result<Vec<u8>, DeviceControlError> {
        unreachable!()
    }
    async fn capture_bgra(
        &self,
        _: &str,
    ) -> Result<smix_simctl::surface_capture::CapturedFrame, DeviceControlError> {
        unreachable!()
    }
    async fn pasteboard_set(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn pasteboard_get(&self, _: &str) -> Result<String, DeviceControlError> {
        unreachable!()
    }
    async fn add_media(&self, _: &str, _: &[String]) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn location_set(&self, _: &str, _: f64, _: f64) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn location_start(
        &self,
        _: &str,
        _: &[(f64, f64)],
        _: Option<f64>,
    ) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn location_clear(&self, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn set_permission(
        &self,
        _: &str,
        _: &str,
        _: Permission,
        _: PermissionAction,
    ) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn start_recording(&self, _: &str, _: &Path) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn stop_recording(&self) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn reverse_port(&self, _: &str, _: u16, _: u16) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn reverse_port_remove(&self, _: &str, _: u16) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn wake(&self, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn set_stay_awake(&self, _: &str, _: bool) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn frontmost_app(&self, _: &str) -> Result<Option<Frontmost>, DeviceControlError> {
        unreachable!()
    }
    async fn crash_reports(&self, _: &str) -> Result<Vec<CrashReport>, DeviceControlError> {
        unreachable!()
    }
}

/// An app on `platform` whose reads and acts both go to `reads`.
fn app_on(platform: smix_driver::Platform, reads: StandIn) -> (App, Arc<StandIn>) {
    app_launching(platform, reads, Arc::new(AtomicBool::new(false)))
}

/// [`app_on`], whose device sets `launched` when it launches the app.
fn app_launching(
    platform: smix_driver::Platform,
    reads: StandIn,
    launched: Arc<AtomicBool>,
) -> (App, Arc<StandIn>) {
    let reads = Arc::new(reads);
    let device = Device {
        platform,
        simctl: SimctlClient::new(),
        reads: Arc::clone(&reads),
        launched,
    };
    let driver: Box<dyn smix_driver::Driver> = match platform {
        smix_driver::Platform::Ios => Box::new(SimctlDriver::new(runner())),
        smix_driver::Platform::Android => Box::new(AndroidDriver::new(runner())),
    };
    let udid = match platform {
        smix_driver::Platform::Ios => "SIM-1",
        smix_driver::Platform::Android => "emulator-6554",
    };
    let app = App::new_with(driver, Box::new(device))
        .with_udid(udid)
        .with_reads(Arc::clone(&reads) as Arc<dyn super::super::LifecycleReads>);
    (app, reads)
}

fn options(clear_state: bool) -> LaunchAppOptions {
    LaunchAppOptions {
        bundle_id: APP.into(),
        clear_state,
        clear_keychain: false,
        arguments: Vec::new(),
        permissions: Vec::new(),
        app_path: None,
        environment: Vec::new(),
        launch_activity: None,
        front: None,
    }
}

/// On Android a launch read asks the user in front once, and a stop read
/// that finds no process asks once for the package's other names.
fn launch_and_stop_reads(reads: &StandIn) -> (usize, usize) {
    (
        reads.count("current-user"),
        reads.count(&format!("ps {APP}:")),
    )
}

#[tokio::test(start_paused = true)]
async fn a_launch_reads_its_stop_once_and_itself_once() {
    let (app, reads) = app_on(smix_driver::Platform::Android, StandIn::new());
    let launched = app
        .launch_and_read(&options(false))
        .await
        .expect("launched");
    assert_eq!(launched.read.verdict, Ok(()));
    assert_eq!(launch_and_stop_reads(&reads), (1, 1));
    let names = reads.names();
    let stop = names.iter().position(|c| c == &format!("terminate {APP}"));
    let start = names.iter().position(|c| c == &format!("launch {APP}"));
    let (Some(stop), Some(start)) = (stop, start) else {
        panic!("a stop and a start were both made: {names:?}");
    };
    assert!(stop < start, "{names:?}");
}

#[tokio::test(start_paused = true)]
async fn launch_fresh_makes_no_launch_read_and_reads_its_stop_once() {
    let (app, reads) = app_on(smix_driver::Platform::Android, StandIn::new());
    app.launch_fresh(APP, true, false, None, &[])
        .await
        .expect("launched");
    assert_eq!(launch_and_stop_reads(&reads), (0, 1));
}

#[tokio::test(start_paused = true)]
async fn launch_fresh_clearing_the_keychain_makes_no_launch_read_and_reads_its_stop_once() {
    let (app, reads) = app_on(smix_driver::Platform::Android, StandIn::new());
    app.launch_fresh(APP, false, true, None, &[])
        .await
        .expect("launched");
    assert_eq!(launch_and_stop_reads(&reads), (0, 1));
}

/// Android takes arguments in pairs. A set that does not pair is refused
/// while the app still runs with its data; iOS passes any argument on.
#[tokio::test(start_paused = true)]
async fn arguments_that_do_not_pair_leave_the_app_as_it_was() {
    let odd = vec!["--debug".to_owned()];
    for clear_state in [false, true] {
        let (app, reads) = app_on(smix_driver::Platform::Android, StandIn::new());
        let opts = LaunchAppOptions {
            arguments: odd.clone(),
            ..options(clear_state)
        };
        let refused = app.launch_and_read(&opts).await.expect_err("refused");
        assert!(refused.to_string().contains("`--debug`"), "{refused}");
        assert_eq!(refused.cause, smix_error::Cause::Flow, "{refused}");
        assert_eq!(reads.names(), Vec::<String>::new());
    }
    let (app, reads) = app_on(smix_driver::Platform::Android, StandIn::new());
    app.launch_fresh(APP, true, false, None, &odd)
        .await
        .expect_err("refused");
    assert_eq!(reads.names(), Vec::<String>::new());

    let stopped = StandIn {
        process: Box::new(|_, _| Ok(false)),
        ..StandIn::new()
    };
    let (app, reads) = app_on(smix_driver::Platform::Ios, stopped);
    app.launch_fresh(APP, true, false, None, &odd)
        .await
        .expect("iOS takes one");
    assert_eq!(reads.count(&format!("launch {APP}")), 1);
}

/// The app named in front is the one the read judges: another package
/// resumed in front is that app, and without the name it is not told.
#[tokio::test(start_paused = true)]
async fn a_launch_naming_the_app_in_front_reads_that_app() {
    for (front, matched) in [(Some(super::OTHER), true), (None, false)] {
        let stand_in = StandIn {
            dump: Box::new(|_| Ok(super::resumed(super::OTHER))),
            windows: Box::new(|_| Ok(super::windows_of(super::OTHER))),
            ..StandIn::new()
        };
        let (app, _) = app_on(smix_driver::Platform::Android, stand_in);
        let opts = LaunchAppOptions {
            front: front.map(str::to_owned),
            ..options(false)
        };
        let read = app.launch_and_read(&opts).await.expect("launched").read;
        assert_eq!(read.verdict.is_ok(), matched, "{front:?}: {read:?}");
        assert_eq!(read.front.as_deref(), Some(super::OTHER), "{read:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_launch_with_clear_state_reads_its_stop_once_and_itself_once() {
    let (app, reads) = app_on(smix_driver::Platform::Android, StandIn::new());
    app.launch_and_read(&options(true)).await.expect("launched");
    assert_eq!(launch_and_stop_reads(&reads), (1, 1));
}

#[tokio::test(start_paused = true)]
async fn a_stop_read_still_running_before_an_environment_relaunch_fails_before_the_second_start() {
    let launched = Arc::new(AtomicBool::new(false));
    let running = Arc::clone(&launched);
    // gone before the launch, running after it
    let stand_in = StandIn {
        process: Box::new(move |_, _| Ok(running.load(Ordering::SeqCst))),
        ..StandIn::new()
    };
    let (app, reads) = app_launching(smix_driver::Platform::Ios, stand_in, launched);
    let opts = LaunchAppOptions {
        environment: vec![("TZ".into(), "Asia/Tokyo".into())],
        ..options(false)
    };
    let failed = app
        .launch_and_read(&opts)
        .await
        .expect_err("the stop failed");
    assert_eq!(failed.code, FailureCode::AssertionFailed, "{failed:?}");
    assert_eq!(
        failed.read,
        Some(smix_runner_wire::ReadValue::flag(true)),
        "{failed:?}"
    );
    let acts: Vec<String> = reads
        .names()
        .into_iter()
        .filter(|c| !c.starts_with("launchd"))
        .collect();
    assert_eq!(
        acts,
        [
            format!("terminate {APP}"),
            format!("launch {APP}"),
            format!("terminate {APP}"),
        ],
        "the second start is not made"
    );
}

#[path = "../../../../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;

fn runner_answering(body: serde_json::Value) -> (plain_runner::Asked, HttpRunnerClient) {
    let (port, asked) = plain_runner::runner(
        &[(
            "/foreground",
            plain_runner::Answer::new("200 OK", body.to_string()),
        )],
        plain_runner::Answer::new("404 Not Found", ""),
    );
    let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    (asked, client)
}

fn android_app(client: HttpRunnerClient) -> App {
    let device = Device {
        platform: smix_driver::Platform::Android,
        simctl: SimctlClient::new(),
        reads: Arc::new(StandIn::new()),
        launched: Arc::new(AtomicBool::new(false)),
    };
    App::new_with(Box::new(AndroidDriver::new(client)), Box::new(device)).with_udid("emulator-6554")
}

#[tokio::test]
async fn foreground_with_another_package_current_after_the_start_is_not_an_error() {
    let (asked, client) = runner_answering(serde_json::json!({
        "ok": false, "status": "not_in_foreground", "error": null,
        "bundleId": APP, "saw": "foreground=com.android.settings"
    }));
    android_app(client)
        .foreground(APP)
        .await
        .expect("the start was made");
    assert_eq!(asked.methods(), ["POST /foreground"]);
}

#[tokio::test]
async fn foreground_of_a_package_with_no_launcher_is_an_error() {
    let (_, client) = runner_answering(serde_json::json!({
        "ok": false, "status": "not_in_foreground", "error": "no_launcher",
        "bundleId": APP, "saw": "no launcher activity"
    }));
    let failed = android_app(client)
        .foreground(APP)
        .await
        .expect_err("nothing to start");
    assert_eq!(failed.code, FailureCode::AppNotRunning, "{failed:?}");
}

/// Nothing outside an Android app reads its data, so what is left is unknown
/// and not nothing.
#[tokio::test(start_paused = true)]
async fn clearing_an_android_app_starts_it_again_and_says_nothing_of_what_is_left() {
    let (app, reads) = app_on(smix_driver::Platform::Android, StandIn::new());
    let cleared = app.clear_app_data_reading(APP).await.expect("cleared");
    assert_eq!(cleared.left, None);
    let acts: Vec<String> = reads.names();
    let clear = acts.iter().position(|c| c == "clear sandbox");
    let start = acts.iter().position(|c| c == &format!("launch {APP}"));
    assert!(clear.is_some() && clear < start, "{acts:?}");
}

/// A session stops and starts the app it was opened for, so another app's
/// data would go while that app runs.
#[tokio::test]
async fn clearing_an_app_the_ios_session_is_not_open_for_sends_nothing() {
    let (port, asked) = plain_runner::runner(&[], plain_runner::Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("S1");
    let reads = Arc::new(StandIn::new());
    let device = Device {
        platform: smix_driver::Platform::Ios,
        simctl: SimctlClient::new(),
        reads: Arc::clone(&reads),
        launched: Arc::new(AtomicBool::new(false)),
    };
    let mut app =
        App::new_with(Box::new(SimctlDriver::new(client)), Box::new(device)).with_udid("SIM-1");
    app.session_app = Some(super::OTHER.into());
    let refused = app
        .clear_app_data_reading(APP)
        .await
        .expect_err("another app's session");
    assert!(refused.message.contains(super::OTHER), "{refused:?}");
    assert_eq!(asked.methods(), Vec::<String>::new());
    assert_eq!(reads.names(), Vec::<String>::new());
}

/// An app that runs writes its data again, so what is left is read between
/// the wipe and the start.
#[test]
fn what_is_left_is_read_before_the_app_starts_again() {
    let code = include_str!("../../lifecycle/clear_data.rs");
    let body = code
        .split("pub async fn clear_app_data_reading(")
        .nth(1)
        .and_then(|rest| rest.split("fn is_the_session_s_app(").next())
        .expect("the body");
    let at = |call: &str| {
        assert_eq!(body.matches(call).count(), 1, "{call}");
        body.find(call)
    };
    assert!(at(".empty_through_session(") < at(".app_sandbox_remains("));
    assert!(at(".app_sandbox_remains(") < at(".launch_through_session("));
}

/// The wipe cannot be taken back, so a start that failed after it does not
/// read as if nothing had happened.
#[tokio::test(start_paused = true)]
async fn a_start_that_failed_after_the_clear_says_first_that_the_data_is_gone() {
    let (app, reads) = app_on(smix_driver::Platform::Android, StandIn::new());
    let failed = app
        .clear_app_data_reading(DOES_NOT_START)
        .await
        .expect_err("not started");
    assert!(
        failed.message.starts_with(&format!(
            "the data of {DOES_NOT_START} is gone, and the app was not started again: "
        )),
        "{failed:?}"
    );
    assert!(failed.message.contains("no launcher"), "{failed:?}");
    assert!(reads.names().iter().any(|act| act == "clear sandbox"));
}
