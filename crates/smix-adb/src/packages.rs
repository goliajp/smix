//! Android package, process and intent operations.

use std::path::Path;

/// `s` as one word for the device's `sh`: single-quoted, with any single
/// quote inside closed, escaped and reopened.
pub(crate) fn shell_quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

impl crate::AdbClient {
    /// Check the package manager's filtered list for this exact package.
    pub async fn package_installed(
        &self,
        serial: &str,
        package: &str,
    ) -> Result<bool, crate::AdbError> {
        let out = self
            .shell(serial, &["pm", "list", "packages", &shell_quoted(package)])
            .await?;
        if out
            .lines()
            .any(|line| !line.trim().is_empty() && !line.trim().starts_with("package:"))
        {
            return Err(crate::AdbError::Malformed {
                subcommand: "shell pm list packages".into(),
                detail: format!("{serial}: {out:?}"),
            });
        }
        Ok(lists_package(&out, package))
    }

    /// Read the package manager's detailed state for one installed package.
    pub async fn package_dump(
        &self,
        serial: &str,
        package: &str,
    ) -> Result<String, crate::AdbError> {
        self.shell(serial, &["dumpsys", "package", &shell_quoted(package)])
            .await
    }

    /// Whether pidof found a live process with this exact name.
    pub async fn process_running(&self, serial: &str, app: &str) -> Result<bool, crate::AdbError> {
        let out = self
            .run_output(Some(serial), "shell", &["pidof", &shell_quoted(app)])
            .await?;
        if let Some(running) = crate::screen_state::pidof_result(&out) {
            return Ok(running);
        }
        let subcommand = format!("shell pidof {app}");
        if out.status.success() {
            return Err(crate::AdbError::Malformed {
                subcommand,
                detail: format!("{serial}: pidof did not return process IDs"),
            });
        }
        let detail = if out.stderr.trim_ascii().is_empty() {
            &out.stdout
        } else {
            &out.stderr
        };
        Err(crate::AdbError::NonZeroExit {
            subcommand,
            serial: Some(serial.into()),
            code: out.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(detail).into_owned(),
        })
    }

    /// Ask the activity manager to reclaim a background package.
    pub async fn kill_background(&self, serial: &str, app: &str) -> Result<(), crate::AdbError> {
        self.shell(serial, &["am", "kill", &shell_quoted(app)])
            .await?;
        Ok(())
    }

    /// Open a VIEW intent with the complete URL as one device-shell argument.
    pub async fn open_url(&self, serial: &str, url: &str) -> Result<(), crate::AdbError> {
        self.shell(
            serial,
            &[
                "am",
                "start",
                "-a",
                "android.intent.action.VIEW",
                "-d",
                &shell_quoted(url),
            ],
        )
        .await?;
        Ok(())
    }
}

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

/// Whether `pidof` finds a live process of this exact name on the device.
pub fn running(serial: &str, package: &str) -> Result<bool, String> {
    let out = crate::device_command(serial)
        .args(["shell", "pidof", package])
        .output()
        .map_err(|e| format!("could not run `adb -s {serial} shell pidof {package}`: {e}"))?;
    crate::screen_state::pidof_result(&out).ok_or_else(|| {
        format!(
            "`adb -s {serial} shell pidof {package}` exited {} without saying: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )
    })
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
    Ok(lists_package(
        &String::from_utf8_lossy(&out.stdout),
        package,
    ))
}

fn lists_package(listing: &str, package: &str) -> bool {
    listing
        .lines()
        .any(|l| l.trim().strip_prefix("package:") == Some(package))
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
    #[test]
    fn a_link_is_one_word_for_the_device_shell() {
        assert_eq!(shell_quoted("x://h?a=1&b=2"), "'x://h?a=1&b=2'");
        assert_eq!(shell_quoted("it's"), "'it'\\''s'");
    }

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
