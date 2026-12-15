//! `stopApp` and `killApp` on a physical iPhone end the app through the
//! runner, which reads the app's state back: a state read as running
//! fails, and an answer with no state passes with a note that the stop
//! was not read back.
//!
//! devicectl cannot end an app by its bundle id, and the refusal it gives
//! said "do it through the runner session" to a flow already in one. The
//! phone here is the real devicectl backend with a made-up identifier:
//! nothing reaches devicectl, because the stop is asked of the runner,
//! which is a stand-in on a local port. A simulator is still stopped by
//! its device control, and the runner is not asked.

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use smix_sdk::devicectl_device::DevicectlClient;
use smix_sdk::{
    App, Cause, DeviceControl, DeviceControlError, HttpRunnerClient, Permission, PermissionAction,
    Posture, SimctlClient, SimctlDriver,
};

use crate::plain_runner::{Answer, Asked, runner};

const PHONE: &str = "00008110-000A1B2C3D4E5F61";
const APP: &str = "com.example.stopped";
const TERMINATE: &str = "/session/terminate-app";

fn driver_on(answer: Answer, session: bool) -> (SimctlDriver, Asked) {
    let (port, asked) = runner(&[(TERMINATE, answer)], Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    if session {
        client.set_session_id("test-session");
    }
    (SimctlDriver::new(client), asked)
}

fn phone_answering(answer: Answer) -> (App, Asked) {
    let (driver, asked) = driver_on(answer, true);
    let app = App::new_with(Box::new(driver), Box::new(DevicectlClient::new(PHONE)))
        .with_udid(PHONE)
        .with_bundle_id(APP);
    (app, asked)
}

fn ended_as(state: u8) -> Answer {
    Answer::new(
        "200 OK",
        format!(
            r#"{{"ok":true,"wallMs":40,"terminalState":{state},"terminatedCooperatively":{}}}"#,
            state == 1
        ),
    )
}

#[tokio::test]
async fn a_phone_s_app_is_ended_by_its_runner_and_read_back() {
    let (app, asked) = phone_answering(ended_as(1));
    let note = app
        .terminate(APP)
        .await
        .expect("the runner read it as not running");
    assert_eq!(note, None);
    assert_eq!(asked.methods(), [format!("POST {TERMINATE}")]);
    let body = asked.lock().unwrap()[0].1.clone();
    assert_eq!(body["sessionId"], "test-session", "{body}");
}

#[tokio::test]
async fn a_phone_s_app_read_back_as_running_fails_the_stop_on_the_device() {
    let (app, asked) = phone_answering(ended_as(4));
    let failed = app.terminate(APP).await.expect_err("still in front");
    assert_eq!(failed.cause, Cause::Device, "{}", failed.message);
    assert!(
        failed.message.contains(
            "the runner was asked to end the app and then read its state as runningForeground"
        ),
        "{}",
        failed.message
    );
    assert!(
        failed.message.contains("not notRunning"),
        "{}",
        failed.message
    );
    assert_eq!(asked.methods().len(), 1);
}

#[tokio::test]
async fn a_stop_whose_state_was_not_said_passes_and_says_it_was_not_read_back() {
    for (answer, says) in [
        (
            ended_as(0),
            "the runner was asked to end the app and gave no state for it",
        ),
        (
            Answer::new("200 OK", r#"{"ok":false,"wallMs":0}"#),
            "answered ok:false",
        ),
    ] {
        let (app, asked) = phone_answering(answer);
        let note = app
            .terminate(APP)
            .await
            .expect("a stop that was not read back is not a failure")
            .expect("and it is said");
        assert!(note.contains(says), "{note}");
        assert!(note.contains("the stop was not read back"), "{note}");
        assert_eq!(asked.methods().len(), 1);
    }
}

#[tokio::test]
async fn another_app_on_a_phone_is_refused_by_name_and_nothing_is_asked() {
    let (app, asked) = phone_answering(ended_as(1));
    let failed = app
        .terminate("com.example.other")
        .await
        .expect_err("the runner holds only the session's app");
    assert_eq!(failed.cause, Cause::Flow, "{}", failed.message);
    assert!(
        failed.message.contains("com.example.other"),
        "{}",
        failed.message
    );
    assert!(
        failed.message.contains(&format!("opened for, {APP}")),
        "{}",
        failed.message
    );
    let hint = failed.hint.clone().unwrap_or_default();
    assert!(hint.contains("--app com.example.other"), "{hint}");
    assert!(
        !failed
            .to_prompt()
            .contains("do it through the runner session"),
        "{}",
        failed.to_prompt()
    );
    assert!(asked.methods().is_empty(), "{:?}", asked.methods());
}

#[tokio::test]
async fn a_phone_with_no_session_is_told_to_open_one() {
    let (driver, asked) = driver_on(ended_as(1), false);
    let app = App::new_with(Box::new(driver), Box::new(DevicectlClient::new(PHONE)))
        .with_udid(PHONE)
        .with_bundle_id(APP);
    let failed = app.terminate(APP).await.expect_err("no session");
    assert_eq!(failed.cause, Cause::Flow, "{}", failed.message);
    assert!(
        failed.message.contains("no session is open"),
        "{}",
        failed.message
    );
    assert!(asked.methods().is_empty(), "{:?}", asked.methods());
}

#[tokio::test]
async fn a_simulator_s_app_is_still_ended_by_its_device_control() {
    let (driver, asked) = driver_on(ended_as(1), true);
    let ended = Arc::new(Mutex::new(Vec::new()));
    let simulator = Simulator {
        simctl: SimctlClient::new(),
        ended: Arc::clone(&ended),
    };
    let app = App::new_with(Box::new(driver), Box::new(simulator))
        .with_udid("SIM-UDID")
        .with_bundle_id(APP);
    let note = app
        .terminate("com.example.other")
        .await
        .expect("simctl's stop");
    assert_eq!(note, None);
    assert_eq!(*ended.lock().unwrap(), ["com.example.other"]);
    assert!(asked.methods().is_empty(), "{:?}", asked.methods());
}

#[tokio::test]
async fn set_posture_on_a_phone_says_it_is_a_physical_device() {
    let (app, asked) = phone_answering(ended_as(1));
    let failed = app
        .set_posture(Posture::Closed)
        .await
        .expect_err("a phone has no simulated hinge");
    assert!(
        failed
            .message
            .contains("this device is a physical iPhone or iPad"),
        "{}",
        failed.message
    );
    assert!(!failed.message.contains("is Ios"), "{}", failed.message);
    assert!(asked.methods().is_empty(), "{:?}", asked.methods());
}

/// An Apple simulator's device control: it has simctl behind it, and
/// writes down each app it is asked to end.
struct Simulator {
    simctl: SimctlClient,
    ended: Arc<Mutex<Vec<String>>>,
}
#[async_trait]
impl DeviceControl for Simulator {
    fn platform(&self) -> smix_driver::Platform {
        smix_driver::Platform::Ios
    }
    fn is_physical(&self, _: &str) -> bool {
        false
    }
    fn as_ios_simctl(&self) -> Option<&SimctlClient> {
        Some(&self.simctl)
    }
    async fn launch(&self, _: &str, _: &str) -> Result<u32, DeviceControlError> {
        unreachable!()
    }
    async fn launch_with_args(
        &self,
        _: &str,
        _: &str,
        _: &[String],
        _: Option<&str>,
    ) -> Result<u32, DeviceControlError> {
        unreachable!()
    }
    async fn terminate(&self, _: &str, bundle_id: &str) -> Result<(), DeviceControlError> {
        self.ended.lock().unwrap().push(bundle_id.to_string());
        Ok(())
    }
    async fn install(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn uninstall(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn keychain_reset(&self, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn privacy_reset_all(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
    }
    async fn clear_app_sandbox(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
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
    async fn frontmost_app(
        &self,
        _: &str,
    ) -> Result<Option<smix_sdk::device_control::Frontmost>, DeviceControlError> {
        unreachable!()
    }
    async fn crash_reports(
        &self,
        _: &str,
    ) -> Result<Vec<smix_sdk::device_control::CrashReport>, DeviceControlError> {
        unreachable!()
    }
}
