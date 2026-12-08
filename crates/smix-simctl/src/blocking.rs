//! Simulator operations used by synchronous runner startup and cleanup.

use crate::DeviceControlError;
use std::{process::Command, time::Instant};

/// A blocking simctl command for a caller that needs the original output.
#[must_use]
pub fn command() -> Command {
    let mut command = Command::new("xcrun");
    command.arg("simctl");
    command
}

pub(crate) fn run(subcommand: &str, args: &[&str]) -> Result<(), DeviceControlError> {
    let started = Instant::now();
    let output = command().arg(subcommand).args(args).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(DeviceControlError::NonZeroExit {
        subcommand: subcommand.into(),
        argv: ["xcrun", "simctl", subcommand]
            .into_iter()
            .chain(args.iter().copied())
            .map(String::from)
            .collect(),
        code: output.status.code().unwrap_or(-1),
        stderr: String::from_utf8_lossy(&output.stderr).trim().into(),
        wall_ms: started.elapsed().as_millis() as u64,
    })
}

/// Start the app on a simulator before retrying runner attachment.
pub fn launch_app(udid: &str, bundle: &str) -> Result<(), DeviceControlError> {
    run("launch", &[udid, bundle])
}

/// Whether the requested shutdown changed the state of the simulator.
pub enum ShutdownOutcome {
    /// simctl completed the shutdown.
    Closed,
    /// simctl reported that the device was already shut down.
    AlreadyOff,
}

/// Shut down one simulator and distinguish an already completed shutdown.
pub fn shutdown(udid: &str) -> Result<ShutdownOutcome, DeviceControlError> {
    match run("shutdown", &[udid]) {
        Ok(()) => Ok(ShutdownOutcome::Closed),
        Err(DeviceControlError::NonZeroExit { stderr, .. })
            if stderr.contains("Unable to shutdown device in current state: Shutdown") =>
        {
            Ok(ShutdownOutcome::AlreadyOff)
        }
        Err(error) => Err(error),
    }
}
