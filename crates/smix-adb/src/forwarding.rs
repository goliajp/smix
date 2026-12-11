//! Blocking adb port forwards used during Android runner startup and shutdown.

use std::io;
use std::process::{Command, Output};

pub(crate) fn endpoints(host: u16, device: u16) -> [String; 2] {
    [format!("tcp:{host}"), format!("tcp:{device}")]
}

fn command(serial: &str) -> Command {
    let mut cmd = crate::device_command(serial);
    cmd.arg("forward");
    cmd
}

/// Forward a TCP port on the host to the given port on the device.
pub fn install(serial: &str, host: u16, device: u16) -> Result<(), crate::ForwardError> {
    let [host, device] = endpoints(host, device);
    let out = command(serial)
        .args([&host, &device])
        .output()
        .map_err(crate::ForwardError::NotRun)?;
    if out.status.success() {
        return Ok(());
    }
    Err(crate::ForwardError::Refused {
        host,
        device,
        stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
    })
}

/// Read the forward list, including adb's exit status and stderr.
pub fn list(serial: &str) -> io::Result<Output> {
    command(serial).arg("--list").output()
}

/// Remove the forward on the specified host port.
pub fn remove(serial: &str, port: u16) -> Result<(), crate::NoAnswer> {
    let shown = format!("adb -s {serial} forward --remove tcp:{port}");
    let out = command(serial)
        .args(["--remove", &format!("tcp:{port}")])
        .output()
        .map_err(|e| crate::NoAnswer::not_run(&shown, &e))?;
    if out.status.success() {
        return Ok(());
    }
    Err(crate::NoAnswer::exited(shown, &out))
}

/// Serials with a forward listening on this TCP port on the host.
pub fn owners(port: u16) -> Result<Vec<String>, String> {
    Ok(parse_adb_forwards(&all_forwards()?, port))
}

/// Serials holding the local `port`, read off `adb forward --list`.
///
/// Its rows are `<serial> tcp:<local> tcp:<remote>`, and the local port
/// is the one being asked about — not the remote, which is the same
/// `28080` on every device and is exactly what makes these easy to
/// misread.
pub fn parse_adb_forwards(text: &str, port: u16) -> Vec<String> {
    let want = format!("tcp:{port}");
    text.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let serial = f.next()?;
            let local = f.next()?;
            (local == want).then(|| serial.to_string())
        })
        .collect()
}

/// What `adb forward --list` prints, asked of the adb server's socket;
/// with no server up, of the client, which starts one.
fn all_forwards() -> Result<String, String> {
    if let Ok(text) = crate::server::host_query("host:list-forward") {
        return Ok(text);
    }
    let out = crate::std_command()?
        .args(["forward", "--list"])
        .output()
        .map_err(|e| format!("`adb` could not be run: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`adb forward --list` exited {}",
            out.status.code().unwrap_or(-1)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The outcome of removing a reverse TCP route.
pub enum ReverseRemoval {
    /// adb acknowledged removal of the route.
    Removed,
    /// adb reported that the device carrying the route is gone.
    DeviceGone,
}

/// Remove the device-side TCP listener, preserving other adb errors.
pub fn remove_reverse(serial: &str, device_port: u16) -> Result<ReverseRemoval, String> {
    let port = format!("tcp:{device_port}");
    let out = crate::std_command()?
        .args(["-s", serial, "reverse", "--remove", &port])
        .output()
        .map_err(|e| format!("could not run adb -s {serial} reverse --remove {port}: {e}"))?;
    if out.status.success() {
        return Ok(ReverseRemoval::Removed);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    if device_is_gone(&stderr) {
        return Ok(ReverseRemoval::DeviceGone);
    }
    Err(format!(
        "adb -s {serial} reverse --remove {port} failed: {}",
        stderr.trim()
    ))
}

/// Does adb's complaint mean the device itself is no longer there?
///
/// Read from stderr because adb exits 1 for both "no such device" and
/// "that route is not open", and only the first is a close that already
/// happened.
fn device_is_gone(stderr: &str) -> bool {
    let s = stderr.to_ascii_lowercase();
    // Measured 2026-09-23: `adb -s emulator-9999 reverse --remove
    // tcp:8080` answers `adb: error: device 'emulator-9999' not found`.
    // The serial sits between the two words, so a match on "device not
    // found" never fires — the first draft here had exactly that, and
    // the test caught it.
    (s.contains("device ") && s.contains(" not found"))
        || s.contains("device offline")
        || s.contains("no devices")
}

#[cfg(test)]
mod tests {
    use super::device_is_gone;

    /// The shape of what adb printed on 2026-09-23 for a serial with
    /// nothing attached and for a route that was never opened; the serial
    /// is moved to a port no emulator takes.
    #[test]
    fn only_a_missing_device_reads_as_a_close_that_already_happened() {
        assert!(device_is_gone("adb: device 'emulator-6554' not found\n"));
        assert!(device_is_gone("error: device offline\n"));
        // A route that is not open is a failure to close, not a device
        // that went away: something opened it and this could not shut
        // it. Reading it as gone would report a clean teardown while
        // the device still holds the route.
        assert!(!device_is_gone("error: listener 'tcp:8080' not found\n"));
        // The empty case is the one that matters: a close that produced
        // no complaint at all must not be read as "the device left".
        assert!(!device_is_gone(""));
    }
}
