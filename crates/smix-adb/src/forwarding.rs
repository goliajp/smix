//! Blocking adb port forwards used during Android runner startup and shutdown.

use std::io;
use std::process::{Command, Output};

pub(crate) fn endpoints(host: u16, device: u16) -> [String; 2] {
    [format!("tcp:{host}"), format!("tcp:{device}")]
}

fn command(serial: &str) -> Command {
    let mut cmd = Command::new(&crate::adb_path().0);
    cmd.args(["-s", serial, "forward"]);
    cmd
}

/// Forward a TCP port on the host to the given port on the device.
pub fn install(serial: &str, host: u16, device: u16) -> Result<(), String> {
    let ports = endpoints(host, device);
    let out = command(serial)
        .args(&ports)
        .output()
        .map_err(|e| format!("adb forward: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "adb forward {} {} failed: {}",
        ports[0],
        ports[1],
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

/// Read the forward list, including adb's exit status and stderr.
pub fn list(serial: &str) -> io::Result<Output> {
    command(serial).arg("--list").output()
}

/// Remove the forward on the specified host port.
pub fn remove(serial: &str, port: u16) -> Result<(), String> {
    let out = command(serial)
        .args(["--remove", &format!("tcp:{port}")])
        .output()
        .map_err(|e| format!("could not run `adb -s {serial} forward --remove tcp:{port}`: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "`adb -s {serial} forward --remove tcp:{port}` exited {}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}
