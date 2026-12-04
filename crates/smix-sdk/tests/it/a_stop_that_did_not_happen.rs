//! `launchApp` stops the app first, and a stop that did not happen is no
//! longer read as "it was not running".
//!
//! The device here answers `terminate` the way it is told to: with a real
//! failure (a shut-down simulator's answer), or with the physical-iPhone
//! backend's own refusal, taken from that backend rather than retyped.

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use smix_sdk::devicectl_device::DevicectlClient;
use smix_sdk::{
    App, DeviceControl, DeviceControlError, HttpRunnerClient, LaunchAppOptions, Permission,
    PermissionAction, SimctlDriver,
};

enum Stop {
    Fails,
    RefusedOnAPhone,
}

struct Device {
    stop: Stop,
    launched: Arc<Mutex<bool>>,
}

#[async_trait]
impl DeviceControl for Device {
    fn platform(&self) -> smix_driver::Platform {
        // Android: nothing after the launch waits on a runner
        smix_driver::Platform::Android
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
        *self.launched.lock().unwrap() = true;
        Ok(1)
    }
    async fn terminate(&self, udid: &str, bundle_id: &str) -> Result<(), DeviceControlError> {
        match self.stop {
            Stop::Fails => Err(DeviceControlError::non_zero_exit(
                "terminate",
                149,
                "Unable to lookup in current state: Shutdown",
            )),
            Stop::RefusedOnAPhone => DevicectlClient::new(udid).terminate(udid, bundle_id).await,
        }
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

fn launch_app(stop: Stop) -> (App, Arc<Mutex<bool>>) {
    let launched = Arc::new(Mutex::new(false));
    let device = Device {
        stop,
        launched: Arc::clone(&launched),
    };
    let runner = HttpRunnerClient::with_base("http://127.0.0.1:1");
    let app = App::new_with(Box::new(SimctlDriver::new(runner)), Box::new(device))
        .with_udid("emulator-5554");
    (app, launched)
}

fn options() -> LaunchAppOptions {
    LaunchAppOptions {
        bundle_id: "com.example.subject".into(),
        clear_state: false,
        clear_keychain: false,
        arguments: Vec::new(),
        permissions: Vec::new(),
        app_path: None,
        environment: Vec::new(),
        launch_activity: None,
    }
}

#[tokio::test]
async fn a_stop_that_failed_fails_the_launch() {
    let (app, launched) = launch_app(Stop::Fails);
    let err = app
        .launch_app_with_options(&options())
        .await
        .expect_err("the stop failed and launchApp went ahead");
    assert!(err.message.contains("Shutdown"), "{}", err.message);
    assert!(
        !*launched.lock().unwrap(),
        "launched after a stop that failed"
    );
}

#[tokio::test]
async fn a_phone_that_cannot_stop_launches_and_says_so() {
    let (app, launched) = launch_app(Stop::RefusedOnAPhone);
    let warnings = app
        .launch_app_with_options(&options())
        .await
        .expect("a physical iPhone's refusal to stop by bundle id must not fail every launchApp");
    assert!(*launched.lock().unwrap(), "not launched");
    let said = warnings.join("\n");
    assert!(
        said.contains("com.example.subject was not stopped"),
        "{said:?}"
    );
    assert!(said.contains("Instead:"), "{said:?}");
}
