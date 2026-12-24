//! The reads asked of the real device: adb, the simulator's launchd, and
//! the runner.

use async_trait::async_trait;
use smix_adb::AdbClient;
use smix_runner_client::HttpRunnerClient;
use smix_runner_client::route_limits::APP_LAUNCHED_MS;
use smix_runner_wire::Windows;
use smix_selector_resolver::failure::ExpectationFailure;
use smix_simctl::SimctlClient;

use super::{LifecycleReads, Seen};

/// [`LifecycleReads`] of the device itself.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeviceReads;

#[async_trait]
impl LifecycleReads for DeviceReads {
    async fn activity_dump(&self, serial: &str) -> Result<String, String> {
        AdbClient::new()
            .shell(serial, &["dumpsys", "activity", "activities"])
            .await
            .map_err(|e| e.to_string())
    }

    async fn windows(&self, runner: &HttpRunnerClient) -> Result<Windows, String> {
        runner.windows().await.map_err(|e| {
            not_reached(runner, &e, "its window list")
                .unwrap_or_else(|| format!("the runner's window list was not read: {e}"))
        })
    }

    async fn current_user(&self, serial: &str) -> Result<Option<u32>, String> {
        AdbClient::new()
            .current_user(serial)
            .await
            .map_err(|e| e.to_string())
    }

    async fn pids(&self, serial: &str, app: &str) -> Result<Vec<u32>, String> {
        match AdbClient::new().pidof(serial, app).await {
            Ok(Ok(pids)) => Ok(pids),
            Ok(Err(printed)) => Err(format!("pidof {app} printed {printed:?}, not pids")),
            Err(e) => Err(e.to_string()),
        }
    }

    async fn processes_named(&self, serial: &str, prefix: &str) -> Result<Vec<String>, String> {
        AdbClient::new()
            .processes_named(serial, prefix)
            .await
            .map_err(|e| e.to_string())
    }

    async fn user_of(&self, serial: &str, pid: u32) -> Result<Option<u32>, String> {
        AdbClient::new()
            .user_of(serial, pid)
            .await
            .map_err(|e| e.to_string())
    }

    async fn has_process(&self, udid: &str, app: &str) -> Result<bool, String> {
        SimctlClient::new()
            .app_is_running(udid, app)
            .await
            .map_err(|e| e.to_string())
    }

    async fn xcuitest_sees(
        &self,
        runner: &HttpRunnerClient,
        launched: &str,
        front: Option<&str>,
    ) -> Seen {
        match runner.app_launched(launched, front).await {
            Ok(said) if said.seen == "not-asked" => {
                Seen::NotAsked("the runner cannot wait for an app to come in front".into())
            }
            Ok(said) if said.seen == "not-answered" => Seen::NotAsked(format!(
                "XCUITest did not say within the runner's {} s whether the app is in front: \
                 another request, or a call that did not come back, held it for some or all of \
                 that time",
                APP_LAUNCHED_MS / 1000
            )),
            Ok(said) => Seen::Said(said),
            Err(e) => Seen::NotAsked(
                not_reached(runner, &e, "whether XCUITest sees the app in front")
                    .unwrap_or_else(|| format!("the runner was not answered: {e}")),
            ),
        }
    }

    async fn launch_with_environment(
        &self,
        udid: &str,
        app: &str,
        args: &[String],
        env: &[(String, String)],
    ) -> Result<(), ExpectationFailure> {
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        SimctlClient::new()
            .launch_with_args_and_env(udid, app, args, &env)
            .await
            .map(|_| ())
            .map_err(crate::simctl_to_failure)
    }
}

/// The sentence every command gives for `what`, when `e` says no runner
/// ever answered on `runner`'s port.
fn not_reached(
    runner: &HttpRunnerClient,
    e: &smix_runner_client::RunnerTransportError,
    what: &str,
) -> Option<String> {
    let port = runner.port()?;
    smix_driver::no_runner_answered(e)
        .then(|| smix_runner_client::recorded_and_unanswered(port, what))
}
