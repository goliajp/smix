//! Blocking Android emulator shutdown during lease reconciliation.

use std::io;
use std::process::Output;
use std::time::Duration;

use crate::wait::Deadline;
use crate::{AdbClient, AdbError};

/// Whether a stop request was necessary.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// The emulator disappeared after accepting the stop request.
    Stopped,
    /// The initial inventory already showed the emulator was absent.
    AlreadyStopped,
}

/// Stop an emulator if present and wait for it to leave the server inventory.
pub fn stop_if_listed(serial: &str) -> Result<Stop, String> {
    if !listed(serial).map_err(|why| format!("whether {serial} is running is unknown: {why}"))? {
        return Ok(Stop::AlreadyStopped);
    }
    let out = crate::std_command()?
        .args(["-s", serial, "emu", "kill"])
        .output()
        .map_err(|e| format!("could not run adb emu kill: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("adb -s {serial} emu kill failed: {}", said.trim()));
    }
    let deadline = Deadline::after(Duration::from_secs(60));
    loop {
        let look = deadline.look();
        if !listed(serial).map_err(|why| {
            format!("`emu kill` was sent to {serial}, and whether it stopped is unknown: {why}")
        })? {
            return Ok(Stop::Stopped);
        }
        if deadline.passed_by(look) {
            return Err(format!(
                "{serial} was still listed by adb 60 s after `emu kill`"
            ));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn listed(serial: &str) -> Result<bool, String> {
    let out = crate::std_command()
        .map_err(io::Error::other)
        .and_then(|mut cmd| cmd.arg("devices").output());
    emulator_listed(serial, out)
}

fn emulator_listed(serial: &str, out: io::Result<Output>) -> Result<bool, String> {
    let out = out.map_err(|e| format!("could not run `adb devices`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`adb devices` exited {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text =
        std::str::from_utf8(&out.stdout).map_err(|e| format!("invalid adb inventory: {e}"))?;
    inventory_contains(serial, text).map_err(|e| e.to_string())
}

fn inventory_contains(serial: &str, text: &str) -> Result<bool, AdbError> {
    if text.lines().next().map(str::trim) != Some("List of devices attached") {
        return Err(AdbError::Malformed {
            subcommand: "devices".into(),
            detail: "adb inventory is missing its device list header".into(),
        });
    }
    Ok(crate::parse_devices_stdout(text)?
        .iter()
        .any(|device| device.serial == serial))
}

impl AdbClient {
    /// Is this exact serial listed, including offline devices?
    pub async fn serial_is_listed(&self, serial: &str) -> Result<bool, AdbError> {
        let (text, _) = self.run_capture(None, "devices", &[]).await?;
        inventory_contains(serial, &text)
    }

    /// Stop the emulator. Accept a rejected stop only if a fresh inventory
    /// confirms that the device disappeared before the request reached it.
    pub async fn ensure_emulator_stopped(&self, serial: &str) -> Result<(), AdbError> {
        match self.stop_emulator(serial).await {
            Err(error @ AdbError::NonZeroExit { .. }) => {
                if matches!(&error, AdbError::NonZeroExit { subcommand, .. } if subcommand == "emu kill")
                    && matches!(self.serial_is_listed(serial).await, Ok(false))
                {
                    Ok(())
                } else {
                    Err(error)
                }
            }
            result => result,
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    fn devices(code: i32, stdout: &str) -> std::io::Result<std::process::Output> {
        use std::os::unix::process::ExitStatusExt;
        Ok(std::process::Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: stdout.as_bytes().to_vec(),
            stderr: b"adb: cannot connect to daemon".to_vec(),
        })
    }

    #[test]
    fn an_adb_that_did_not_answer_is_not_a_stopped_emulator() {
        let unrun = emulator_listed("emulator-5554", Err(std::io::Error::other("no adb")));
        assert!(
            unrun.as_ref().is_err_and(|e| e.contains("no adb")),
            "expected Err for an adb that did not start, got {unrun:?}"
        );
        let failed = emulator_listed("emulator-5554", devices(1, ""));
        assert!(
            failed.as_ref().is_err_and(|e| e.contains("cannot connect")),
            "expected Err for a non-zero, empty adb devices, got {failed:?}"
        );
        let list = "List of devices attached\nemulator-5556\tdevice\n";
        assert_eq!(
            emulator_listed("emulator-5554", devices(0, list)),
            Ok(false)
        );
        assert_eq!(emulator_listed("emulator-5556", devices(0, list)), Ok(true));
    }

    #[test]
    fn partial_or_malformed_inventory_cannot_confirm_absence() {
        for answer in [
            devices(1, "List of devices attached\n"),
            devices(0, ""),
            devices(0, "List of devices attached\nbroken\n"),
        ] {
            assert!(emulator_listed("emulator-5554", answer).is_err());
        }
    }
}
