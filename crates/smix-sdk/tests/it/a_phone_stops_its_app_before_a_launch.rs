//! `launchApp` on a physical iPhone stops the app first through the
//! runner session, as `stopApp` does, and reads the stop back by the same
//! rule: read as not running goes on quietly, not read goes on and says
//! so, read as still running fails the launch on the device. Without a
//! session for the app the launch goes ahead and names how to have the
//! stop done.
//!
//! The phone is a stand-in device control with no simulator behind it,
//! which writes down each launch and answers a stop the way the phone
//! backend does, by refusing it.

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use smix_sdk::devicectl_device::DevicectlClient;
use smix_sdk::{
    App, Cause, DeviceControl, DeviceControlError, HttpRunnerClient, LaunchAppOptions, Permission,
    PermissionAction, SimctlDriver,
};

use crate::plain_runner::{Answer, Asked, runner};

const PHONE: &str = "00008110-000A1B2C3D4E5F61";
const APP: &str = "com.example.relaunched";
const TERMINATE: &str = "/session/terminate-app";

fn ended_as(state: u8) -> Answer {
    Answer::new(
        "200 OK",
        format!(r#"{{"ok":true,"wallMs":40,"terminalState":{state}}}"#),
    )
}

/// A phone whose runner answers the stop with `answer`, and whose session,
/// when there is one, was opened for `session_app`.
fn phone(answer: Answer, session_app: Option<&str>) -> (App, Asked, Arc<Mutex<u32>>) {
    let (port, asked) = runner(&[(TERMINATE, answer)], Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    if let Some(app) = session_app {
        client.set_session_id("test-session");
        client.set_target_bundle_id(app);
    }
    let launched = Arc::new(Mutex::new(0));
    let device = Phone {
        launched: Arc::clone(&launched),
    };
    let app = App::new_with(Box::new(SimctlDriver::new(client)), Box::new(device)).with_udid(PHONE);
    (app, asked, launched)
}

fn options() -> LaunchAppOptions {
    LaunchAppOptions {
        bundle_id: APP.into(),
        clear_state: false,
        clear_keychain: false,
        arguments: Vec::new(),
        permissions: Vec::new(),
        app_path: None,
        environment: Vec::new(),
        launch_activity: None,
        front: None,
    }
}

fn stops_asked(asked: &Asked) -> usize {
    let stop = format!("POST {TERMINATE}");
    asked.methods().iter().filter(|m| **m == stop).count()
}

#[tokio::test]
async fn a_stop_read_back_as_ended_launches_and_says_nothing_of_it() {
    let (app, asked, launched) = phone(ended_as(1), Some(APP));
    let warnings = app
        .launch_app_with_options(&options())
        .await
        .expect("launched");
    assert_eq!(*launched.lock().unwrap(), 1);
    assert_eq!(stops_asked(&asked), 1);
    assert!(!warnings.iter().any(|w| w.contains("stop")), "{warnings:?}");
}

#[tokio::test]
async fn a_stop_not_read_back_launches_and_says_so() {
    let (app, asked, launched) = phone(ended_as(0), Some(APP));
    let warnings = app
        .launch_app_with_options(&options())
        .await
        .expect("launched");
    assert_eq!(*launched.lock().unwrap(), 1);
    assert_eq!(stops_asked(&asked), 1);
    let said: Vec<_> = warnings
        .iter()
        .filter(|w| w.contains("not read back"))
        .collect();
    assert_eq!(said.len(), 1, "{warnings:?}");
    assert!(
        said[0].starts_with("launchApp: stopping com.example.relaunched"),
        "{}",
        said[0]
    );
}

#[tokio::test]
async fn a_stop_read_back_as_running_fails_the_launch_on_the_device() {
    let (app, asked, launched) = phone(ended_as(3), Some(APP));
    let failed = app
        .launch_app_with_options(&options())
        .await
        .expect_err("the app was still running");
    assert_eq!(failed.cause, Cause::Device, "{}", failed.message);
    assert!(
        failed.message.contains("runningBackground"),
        "{}",
        failed.message
    );
    assert_eq!(stops_asked(&asked), 1);
    assert_eq!(
        *launched.lock().unwrap(),
        0,
        "launched after a stop that did not happen"
    );
}

#[tokio::test]
async fn without_a_session_for_the_app_the_launch_names_how_to_stop_it_first() {
    for (session_app, says) in [
        (None, "open a session first"),
        (Some("com.example.other"), "--app com.example.relaunched"),
    ] {
        let (app, asked, launched) = phone(ended_as(1), session_app);
        let warnings = app
            .launch_app_with_options(&options())
            .await
            .expect("launched");
        assert_eq!(*launched.lock().unwrap(), 1);
        assert_eq!(stops_asked(&asked), 0, "{session_app:?}");
        let said: Vec<_> = warnings
            .iter()
            .filter(|w| w.contains("was not stopped"))
            .collect();
        assert_eq!(said.len(), 1, "{session_app:?}: {warnings:?}");
        assert!(said[0].contains("Instead: "), "{}", said[0]);
        assert!(said[0].contains(says), "{}", said[0]);
        assert!(
            !said[0].contains("do it through the runner session"),
            "{}",
            said[0]
        );
    }
}

/// A physical iPhone's device control as the SDK sees it: Apple, with no
/// simulator behind it.
struct Phone {
    launched: Arc<Mutex<u32>>,
}

#[async_trait]
impl DeviceControl for Phone {
    fn platform(&self) -> smix_driver::Platform {
        smix_driver::Platform::Ios
    }
    fn is_physical(&self, _: &str) -> bool {
        true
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
        *self.launched.lock().unwrap() += 1;
        Ok(1)
    }
    // the phone backend's own answer: devicectl cannot end an app by its id
    async fn terminate(&self, udid: &str, bundle_id: &str) -> Result<(), DeviceControlError> {
        DevicectlClient::new(udid).terminate(udid, bundle_id).await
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
