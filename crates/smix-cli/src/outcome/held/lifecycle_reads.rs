//! The SDK's launch and stop reads that find another value than the one
//! asked for fail the result they are printed in with the five keys.
//!
//! The device is a stand-in that gives the same answer at every look, on
//! tokio's paused clock, so each read runs to its bound at once.

use async_trait::async_trait;
use smix_runner_client::HttpRunnerClient;
use smix_runner_wire::Windows;
use smix_sdk::lifecycle_read::{self, Asked, LifecycleReads, Seen};
use smix_selector_resolver::failure::ExpectationFailure;
use smix_simctl::registry::DeviceKind;

use crate::outcome::changes::{SIM_LAUNCH, SIM_TERMINATE};
use crate::outcome::held::result_fails_on_what_it_read;

const APP: &str = "dev.smix.fixture";

/// A device on which no activity is resumed and the app has no process,
/// or, with `running`, one on which launchd always lists it.
struct Device {
    running: bool,
}

#[async_trait]
impl LifecycleReads for Device {
    async fn activity_dump(&self, _serial: &str) -> Result<String, String> {
        Ok(
            "ACTIVITY MANAGER ACTIVITIES (dumpsys activity activities)\n  \
            ResumedActivity: null\n"
                .into(),
        )
    }

    async fn windows(&self, _runner: &HttpRunnerClient) -> Result<Windows, String> {
        Err("no runner is asked here".into())
    }

    async fn current_user(&self, _serial: &str) -> Result<Option<u32>, String> {
        Ok(Some(0))
    }

    async fn pids(&self, _serial: &str, _app: &str) -> Result<Vec<u32>, String> {
        Ok(Vec::new())
    }

    async fn processes_named(&self, _serial: &str, _prefix: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    async fn user_of(&self, _serial: &str, _pid: u32) -> Result<Option<u32>, String> {
        Ok(Some(0))
    }

    async fn has_process(&self, _udid: &str, _app: &str) -> Result<bool, String> {
        Ok(self.running)
    }

    async fn xcuitest_sees(
        &self,
        _runner: &HttpRunnerClient,
        _launched: &str,
        _front: Option<&str>,
    ) -> Seen {
        Seen::NotAsked("no runner is up for the device".into())
    }

    async fn launch_with_environment(
        &self,
        _udid: &str,
        _app: &str,
        _args: &[String],
        _env: &[(String, String)],
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
}

#[tokio::test(start_paused = true)]
async fn an_android_launch_whose_app_has_no_process_fails_the_launch() {
    let asked = Asked::of("emulator-6554", DeviceKind::Emulator, APP, None);
    let read = lifecycle_read::launched_with(&asked, &Device { running: false }).await;
    let not = read.verdict.expect_err("none resumed and no process");
    result_fails_on_what_it_read(SIM_LAUNCH.done(None, not.into()), "sim launch");
}

#[tokio::test(start_paused = true)]
async fn a_simulator_launch_whose_app_has_no_process_fails_the_launch() {
    let asked = Asked::of("SIM-UDID", DeviceKind::Simulator, APP, None);
    let read = lifecycle_read::launched_with(&asked, &Device { running: false }).await;
    let not = read.verdict.expect_err("launchd lists no process");
    result_fails_on_what_it_read(SIM_LAUNCH.done(None, not.into()), "sim launch");
}

#[tokio::test(start_paused = true)]
async fn a_stopped_app_still_running_at_the_bound_fails_the_stop() {
    let asked = Asked::of("SIM-UDID", DeviceKind::Simulator, APP, None);
    let read = lifecycle_read::stopped_with(&asked, &Device { running: true }).await;
    let not = read.verdict.expect_err("launchd still lists it");
    result_fails_on_what_it_read(SIM_TERMINATE.done(None, not.into()), "sim terminate");
}
