//! Blocking package operations used by Android runner lifecycle commands.

use std::path::Path;

/// Install a test APK, replacing any existing version on the named device.
pub fn install_test_apk(serial: &str, apk: &Path) -> Result<(), String> {
    let install = crate::device_command(serial)
        .args(["install", "-r", "-t"])
        .arg(apk)
        .output()
        .map_err(|e| format!("adb install: {e}"))?;
    if !install.status.success() {
        return Err(format!(
            "adb install failed: {}",
            String::from_utf8_lossy(&install.stderr).trim()
        ));
    }
    Ok(())
}

/// Stop the named package and report a failed adb invocation to the caller.
pub fn force_stop(serial: &str, package: &str) -> Result<(), String> {
    let out = crate::device_command(serial)
        .args(["shell", "am", "force-stop", package])
        .output()
        .map_err(|e| {
            format!("could not run `adb -s {serial} shell am force-stop {package}`: {e}")
        })?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "`adb -s {serial} shell am force-stop {package}` exited {}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}
