//! A frame of a physical iPhone comes from the runner on the phone.
//!
//! Surface capture is a CoreSimulator facility, and the phone's device
//! control refuses it by name; `waitForAnimationToEnd` compared frames
//! taken that way, so on a phone the step failed on that refusal. The
//! phone here is the real devicectl backend with a made-up identifier:
//! nothing reaches devicectl, because the frame is asked of the runner,
//! which is a stand-in on a local port. A simulator's frame still comes
//! from its device control, and the runner is not asked.

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use smix_sdk::devicectl_device::DevicectlClient;
use smix_sdk::{
    App, CapturedFrame, DeviceControl, DeviceControlError, HttpRunnerClient, Permission,
    PermissionAction, SimctlClient, SimctlDriver,
};

use crate::plain_runner::{Answer, Asked, runner};

const PHONE: &str = "00008110-000A1B2C3D4E5F60";

fn png() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, 4, 4);
        e.set_color(png::ColorType::Grayscale);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&[90; 16])
            .unwrap();
    }
    out
}

fn driver_on(screenshot: Answer) -> (SimctlDriver, Asked) {
    let (port, asked) = runner(
        &[("/screenshot", screenshot)],
        Answer::new("404 Not Found", ""),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    (SimctlDriver::new(client), asked)
}

fn phone_on(screenshot: Answer) -> (App, Asked) {
    let (driver, asked) = driver_on(screenshot);
    let app =
        App::new_with(Box::new(driver), Box::new(DevicectlClient::new(PHONE))).with_udid(PHONE);
    (app, asked)
}

#[tokio::test]
async fn a_phone_s_frame_is_the_runner_s_screenshot() {
    let (app, asked) = phone_on(Answer::bytes("200 OK", png()));
    let frame = app
        .capture_bgra()
        .await
        .expect("a phone's frame is taken by its runner");
    assert!(
        frame == CapturedFrame::Png(png()),
        "not the runner's picture"
    );
    assert_eq!(asked.methods(), ["GET /screenshot"]);
}

#[tokio::test]
async fn a_phone_whose_runner_took_nothing_says_the_runner_s_words() {
    let (app, asked) = phone_on(Answer::new(
        "503 Service Unavailable",
        r#"{"error":"screenshot_unavailable","reason":"XCUIScreen gave no image"}"#,
    ));
    let failed = app.capture_bgra().await.expect_err("a 503 is no frame");
    let said = failed.to_prompt();
    assert!(said.contains("XCUIScreen gave no image"), "{said}");
    assert!(
        !said.contains("not available on a physical device"),
        "{said}"
    );
    assert_eq!(asked.methods(), ["GET /screenshot"]);
}

#[tokio::test]
async fn a_phone_whose_runner_has_no_screenshot_route_is_told_to_bring_it_up_again() {
    let (app, _asked) = phone_on(Answer::new("404 Not Found", ""));
    let failed = app.capture_bgra().await.expect_err("a 404 is no frame");
    let said = failed.to_prompt();
    assert!(said.contains("predates the /screenshot route"), "{said}");
    let hint = failed.hint.expect("a hint");
    for part in [
        smix_driver::bring_up::REPLACE_RUNNER_IOS,
        "`--team <TEAM>` when several teams could sign",
        "`--runner-bundle-prefix <PREFIX>`",
    ] {
        assert!(hint.contains(part), "{part} is missing: {hint}");
    }
}

#[tokio::test]
async fn a_simulator_s_frame_still_comes_from_its_device_control() {
    let (driver, asked) = driver_on(Answer::bytes("200 OK", png()));
    let captured = Arc::new(Mutex::new(0));
    let simulator = Simulator {
        simctl: SimctlClient::new(),
        captured: Arc::clone(&captured),
    };
    let app = App::new_with(Box::new(driver), Box::new(simulator)).with_udid("SIM-UDID");
    let frame = app.capture_bgra().await.expect("the simulator's own frame");
    assert!(frame == simulator_frame(), "not the device control's frame");
    assert_eq!(*captured.lock().unwrap(), 1);
    assert!(asked.methods().is_empty(), "{:?}", asked.methods());
}

fn simulator_frame() -> CapturedFrame {
    CapturedFrame::Bgra {
        width: 1,
        height: 1,
        data: vec![1, 2, 3, 255],
    }
}

/// An Apple simulator's device control: it has simctl behind it, and
/// answers a frame capture itself.
struct Simulator {
    simctl: SimctlClient,
    captured: Arc<Mutex<u32>>,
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
    async fn capture_bgra(&self, _: &str) -> Result<CapturedFrame, DeviceControlError> {
        *self.captured.lock().unwrap() += 1;
        Ok(simulator_frame())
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
    async fn terminate(&self, _: &str, _: &str) -> Result<(), DeviceControlError> {
        unreachable!()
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
