use super::*;
use smix_lease::{CleanupAction, Lease, ProcIdentity, Resource};
use std::cell::RefCell;

mod grant;
mod recording;
mod restart;

/// Records what it was asked to close, and answers however the test
/// needs it to.
struct RecordingExecutor {
    seen: RefCell<Vec<CleanupAction>>,
    clean: bool,
}

impl CleanupExecutor for RecordingExecutor {
    fn execute(&self, _: &str, actions: &[CleanupAction]) -> Vec<CleanupReport> {
        self.seen.borrow_mut().extend_from_slice(actions);
        actions
            .iter()
            .map(|_| CleanupReport {
                line: "handled".into(),
                clean: self.clean,
            })
            .collect()
    }
}

fn executor(clean: bool) -> RecordingExecutor {
    RecordingExecutor {
        seen: RefCell::new(Vec::new()),
        clean,
    }
}

/// Stands in for a device that can record. Reports a pid that is
/// certainly alive — this process — so the ledger row it produces is
/// one a probe would accept.
struct Recorder {
    // `DeviceControl` is `Send + Sync`, so the interior mutability
    // here has to be too — a `RefCell` compiles everywhere except at
    // the trait bound.
    started: std::sync::Mutex<Vec<String>>,
    stopped: std::sync::Mutex<usize>,
    stop_fails: bool,
}

impl Recorder {
    fn new() -> Self {
        Self {
            started: std::sync::Mutex::new(Vec::new()),
            stopped: std::sync::Mutex::new(0),
            stop_fails: false,
        }
    }
    fn whose_stop_fails() -> Self {
        Self {
            stop_fails: true,
            ..Self::new()
        }
    }
    fn stop_count(&self) -> usize {
        *self.stopped.lock().expect("lock")
    }
}

#[async_trait::async_trait]
impl DeviceControl for Recorder {
    fn platform(&self) -> smix_driver::Platform {
        smix_driver::Platform::Ios
    }
    fn is_physical(&self, _: &str) -> bool {
        false
    }
    async fn start_recording(&self, _: &str, path: &Path) -> Result<(), DeviceControlError> {
        self.started
            .lock()
            .expect("lock")
            .push(path.to_string_lossy().into_owned());
        Ok(())
    }
    async fn stop_recording(&self) -> Result<(), DeviceControlError> {
        *self.stopped.lock().expect("lock") += 1;
        if self.stop_fails {
            return Err(DeviceControlError::non_zero_exit(
                "io recordVideo",
                1,
                "recorder would not stop",
            ));
        }
        Ok(())
    }
    async fn recording_pid(&self) -> Option<u32> {
        Some(std::process::id())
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
    ) -> Result<Option<crate::device_control::Frontmost>, DeviceControlError> {
        unreachable!()
    }
    async fn crash_reports(
        &self,
        _: &str,
    ) -> Result<Vec<crate::device_control::CrashReport>, DeviceControlError> {
        unreachable!()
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
}

/// A `DeviceControl` that would panic if anything reached the device.
/// Admission is decided before any of it is touched, so nothing
/// should.
struct NeverCalled;

#[async_trait::async_trait]
impl DeviceControl for NeverCalled {
    fn platform(&self) -> smix_driver::Platform {
        smix_driver::Platform::Ios
    }
    fn is_physical(&self, _: &str) -> bool {
        false
    }
    async fn launch(&self, _: &str, _: &str) -> Result<u32, DeviceControlError> {
        unreachable!("admission tests never reach the device")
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
    async fn frontmost_app(
        &self,
        _: &str,
    ) -> Result<Option<crate::device_control::Frontmost>, DeviceControlError> {
        unreachable!()
    }
    async fn crash_reports(
        &self,
        _: &str,
    ) -> Result<Vec<crate::device_control::CrashReport>, DeviceControlError> {
        unreachable!()
    }
}

fn live_lease(device_id: &str) -> Lease {
    Lease {
        device_id: device_id.into(),
        holder: store::identify_self(),
        acquired_at: store::now_rfc3339(),
        heartbeat_at: store::now_rfc3339(),
        // A runner: a holder left with only a boot row holds nothing.
        resources: vec![
            smix_lease::Row::Known(Resource::Booted { by_us: true }),
            smix_lease::Row::Known(Resource::Runner {
                port: 22087,
                bundle: None,
                log: None,
                proc: store::identify_self(),
            }),
        ],
    }
}

/// A session whose holder died: a boot, and a runner that went with
/// it. The runner row is what makes this abandoned rather than merely
/// a device left switched on — a ledger holding only a boot is the
/// latter, and settling it would shut down a device somebody just
/// asked for.
fn dead_holder_lease(device_id: &str) -> Lease {
    Lease {
        device_id: device_id.into(),
        holder: ProcIdentity {
            pid: 0,
            started_at: "Thu Aug  6 10:00:00 2026".into(),
            cmd: "smix run gone.yaml".into(),
        },
        acquired_at: store::now_rfc3339(),
        heartbeat_at: store::now_rfc3339(),
        resources: vec![
            smix_lease::Row::Known(Resource::Booted { by_us: true }),
            smix_lease::Row::Known(Resource::Runner {
                port: 22087,
                bundle: None,
                log: None,
                proc: ProcIdentity {
                    pid: 0,
                    started_at: "Thu Aug  6 10:00:05 2026".into(),
                    cmd: "xcodebuild test".into(),
                },
            }),
        ],
    }
}
