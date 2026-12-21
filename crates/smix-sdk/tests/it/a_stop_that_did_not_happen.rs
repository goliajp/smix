//! `launchApp` stops the app first, and a stop that did not happen is no
//! longer read as "it was not running".
//!
//! The device here answers `terminate` with a real failure (a shut-down
//! simulator's answer). A physical iPhone, which stops the app through
//! its runner, is in `a_phone_stops_its_app_before_a_launch`.

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use smix_sdk::{
    App, DeviceControl, DeviceControlError, HttpRunnerClient, LaunchAppOptions, Permission,
    PermissionAction, SimctlDriver,
};

struct Device {
    launched: Arc<Mutex<bool>>,
}

#[async_trait]
impl DeviceControl for Device {
    fn platform(&self) -> smix_driver::Platform {
        // Android: nothing after the launch waits on a runner
        smix_driver::Platform::Android
    }
    fn is_physical(&self, _: &str) -> bool {
        false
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
    async fn terminate(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        Err(DeviceControlError::non_zero_exit(
            "terminate",
            149,
            "Unable to lookup in current state: Shutdown",
        ))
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

fn launch_app() -> (App, Arc<Mutex<bool>>) {
    let launched = Arc::new(Mutex::new(false));
    let device = Device {
        launched: Arc::clone(&launched),
    };
    let runner = HttpRunnerClient::with_base("http://127.0.0.1:1");
    let app = App::new_with(Box::new(SimctlDriver::new(runner)), Box::new(device))
        .with_udid("emulator-6554");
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
        front: None,
    }
}

#[tokio::test]
async fn a_stop_that_failed_fails_the_launch() {
    let (app, launched) = launch_app();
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
