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

/// Prepare a blocking instrumentation invocation for a single test method.
pub fn instrumentation(
    serial: &str,
    package: &str,
    runner: &str,
    entry: &str,
) -> std::process::Command {
    let mut cmd = crate::device_command(serial);
    cmd.args(["shell", "am", "instrument", "-w", "-e", "class", entry])
        .arg(format!("{package}/{runner}"));
    cmd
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

/// Is this package present on the device?
///
/// `pm list packages <name>` prefix-matches, so the answer is checked
/// against the exact line rather than "did anything come back".
pub fn installed(serial: &str, package: &str) -> Result<bool, String> {
    installed_from(
        crate::device_command(serial)
            .args(["shell", "pm", "list", "packages", package])
            .output(),
        package,
    )
}

/// [`installed`], given the answer to `pm list packages`.
fn installed_from(
    out: std::io::Result<std::process::Output>,
    package: &str,
) -> Result<bool, String> {
    let out = out.map_err(|e| format!("could not run `pm list packages {package}`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`pm list packages {package}` exited {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|l| l.trim() == format!("package:{package}")))
}

/// Uninstall a package, checking both adb's status and its failure response.
pub fn uninstall(serial: &str, package: &str) -> Result<(), String> {
    let out = crate::device_command(serial)
        .args(["uninstall", package])
        .output()
        .map_err(|e| format!("uninstall {package}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() && !stdout.contains("Failure") {
        return Ok(());
    }
    Err(format!(
        "adb uninstall {package} failed on {serial}: {}",
        if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pm_list(code: i32, stdout: &str) -> std::io::Result<std::process::Output> {
        use std::os::unix::process::ExitStatusExt;
        Ok(std::process::Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: stdout.as_bytes().to_vec(),
            stderr: b"error: device offline".to_vec(),
        })
    }

    #[test]
    fn a_package_list_that_could_not_be_read_is_not_an_answer() {
        let pkg = "dev.smix.runner.test";
        let unrun = installed_from(Err(std::io::Error::other("no adb")), pkg);
        assert!(
            unrun.as_ref().is_err_and(|e| e.contains("no adb")),
            "expected Err for an adb that did not start, got {unrun:?}"
        );
        let failed = installed_from(pm_list(1, ""), pkg);
        assert!(
            failed.as_ref().is_err_and(|e| e.contains("device offline")),
            "expected Err for a non-zero pm list, got {failed:?}"
        );
        let there = format!("package:{pkg}.extra\npackage:{pkg}\n");
        assert_eq!(installed_from(pm_list(0, &there), pkg), Ok(true));
        let prefix_only = format!("package:{pkg}.extra\n");
        assert_eq!(installed_from(pm_list(0, &prefix_only), pkg), Ok(false));
    }
}
