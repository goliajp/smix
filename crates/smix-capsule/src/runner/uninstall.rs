use super::*;
use smix_simctl::registry::DEFAULT_RUNNER_BUNDLE_PREFIX;

/// The two apps an iOS runner is, as a simulator has them: its runner is
/// built unsigned, under the project's own ids.
#[must_use]
pub fn simulator_runner_apps() -> [String; 2] {
    [
        format!("{DEFAULT_RUNNER_BUNDLE_PREFIX}.SmixRunner"),
        format!("{DEFAULT_RUNNER_BUNDLE_PREFIX}.SmixRunnerUITests.xctrunner"),
    ]
}

/// Why the runner's apps were not taken off a simulator.
#[derive(Debug, thiserror::Error)]
pub enum UninstallError {
    /// The device ledgers could not be read; the sentence.
    #[error("{0}")]
    Ledgers(String),
    /// The runner that runs there was not stopped, so nothing was removed.
    #[error(transparent)]
    NotStopped(DownError),
    /// simctl did not say whether an app is there.
    #[error("whether {app} is on {udid} could not be read: {error}")]
    NotRead {
        /// The simulator.
        udid: String,
        /// The app.
        app: String,
        /// simctl's answer.
        error: smix_simctl::DeviceControlError,
    },
    /// simctl did not remove an app that is there.
    #[error("{app} was not removed from {udid}: {error}")]
    NotRemoved {
        /// The simulator.
        udid: String,
        /// The app.
        app: String,
        /// simctl's answer.
        error: smix_simctl::DeviceControlError,
    },
}

/// Stop the runner recorded for the simulator `udid` and remove its two
/// apps. An app that is not there is not asked to go: simctl's answer to
/// that is not told from a removal that failed.
///
/// # Errors
///
/// Which step did not work; what comes after it was not tried.
pub async fn uninstall_simulator(udid: &str) -> Result<(), UninstallError> {
    use crate::runner_state::{Lookup, find};
    let leases = machine_leases().map_err(UninstallError::Ledgers)?;
    let runner = find(&leases, Lookup::Device(udid)).map_err(UninstallError::Ledgers)?;
    let forward =
        crate::runner_rows::recorded_forward(&leases, udid).map_err(UninstallError::Ledgers)?;
    if runner.is_some() || forward.is_some() {
        down_device(udid, false, false).map_err(UninstallError::NotStopped)?;
    }
    let simctl = smix_simctl::SimctlClient::new();
    for app in simulator_runner_apps() {
        let there = simctl.app_is_installed(udid, &app).await;
        let there = there.map_err(|error| UninstallError::NotRead {
            udid: udid.to_string(),
            app: app.clone(),
            error,
        })?;
        if !there {
            println!("runner uninstall: {app} is not installed on {udid}");
            continue;
        }
        let removed = simctl.uninstall(udid, &app).await;
        removed.map_err(|error| UninstallError::NotRemoved {
            udid: udid.to_string(),
            app: app.clone(),
            error,
        })?;
        println!("runner uninstall: {app} removed from {udid}");
    }
    Ok(())
}

/// Whether either of the runner's apps is on the simulator `udid`.
///
/// # Errors
///
/// simctl did not say.
pub async fn simulator_runner_installed(
    udid: &str,
) -> Result<bool, smix_simctl::DeviceControlError> {
    let simctl = smix_simctl::SimctlClient::new();
    for app in simulator_runner_apps() {
        if simctl.app_is_installed(udid, &app).await? {
            return Ok(true);
        }
    }
    Ok(false)
}
