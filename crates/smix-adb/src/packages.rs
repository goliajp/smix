//! Android package, process and intent operations.

use crate::NoAnswer;
use crate::bounded::{DEVICE_BOUND, Unfinished, output_within};
use std::path::Path;

mod processes;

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
        match self.pidof(serial, app).await? {
            Ok(pids) => Ok(!pids.is_empty()),
            Err(_) => Err(crate::AdbError::Malformed {
                subcommand: format!("shell pidof {app}"),
                detail: format!("{serial}: pidof did not return process IDs"),
            }),
        }
    }

    /// The pids pidof lists for this exact process name, none when the app
    /// has no process; or, when it ended well and listed no pids, what it
    /// printed.
    ///
    /// # Errors
    ///
    /// adb or pidof failed.
    pub async fn pidof(
        &self,
        serial: &str,
        app: &str,
    ) -> Result<Result<Vec<u32>, String>, crate::AdbError> {
        let out = self
            .run_output(Some(serial), "shell", &["pidof", &shell_quoted(app)])
            .await?;
        if let Some(pids) = crate::screen_state::pidof_result(&out) {
            return Ok(Ok(pids));
        }
        if out.status.success() {
            return Ok(Err(String::from_utf8_lossy(&out.stdout).trim().to_string()));
        }
        let detail = if out.stderr.trim_ascii().is_empty() {
            &out.stdout
        } else {
            &out.stderr
        };
        Err(crate::AdbError::NonZeroExit {
            subcommand: format!("shell pidof {app}"),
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

    /// `dumpsys activity exit-info <app>`, for [`crate::exit_info::parse_exit_info`].
    ///
    /// # Errors
    ///
    /// adb did not run the command, or it failed.
    pub async fn exit_info_dump(&self, serial: &str, app: &str) -> Result<String, crate::AdbError> {
        let app = shell_quoted(app);
        self.shell(serial, &["dumpsys", "activity", "exit-info", &app])
            .await
    }

    /// Send SIGKILL to `pid` from a root shell.
    ///
    /// # Errors
    ///
    /// adb did not run the command, or the device's `kill` failed.
    pub async fn kill_as_root(&self, serial: &str, pid: u32) -> Result<(), crate::AdbError> {
        self.shell(serial, &["su", "0", "kill", "-9", &pid.to_string()])
            .await?;
        Ok(())
    }

    /// Whether the device has a process with this pid.
    ///
    /// # Errors
    ///
    /// adb did not run the command, it failed, or the device said neither.
    pub async fn pid_is_there(&self, serial: &str, pid: u32) -> Result<bool, crate::AdbError> {
        let proc = format!("/proc/{pid}");
        let said = self
            .shell(
                serial,
                &[
                    "test", "-d", &proc, "&&", "echo", "up", "||", "echo", "gone",
                ],
            )
            .await?;
        match said.trim() {
            "up" => Ok(true),
            "gone" => Ok(false),
            _ => Err(crate::AdbError::Malformed {
                subcommand: format!("shell test -d {proc}"),
                detail: format!("{serial}: expected up or gone, got {said:?}"),
            }),
        }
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
pub fn install_test_apk(serial: &str, apk: &Path) -> Result<(), crate::InstallError> {
    let mut cmd = crate::device_command(serial);
    cmd.args(["install", "-r", "-t"]).arg(apk);
    let install =
        output_within(&mut cmd, crate::command_limit("install")).map_err(|why| match why {
            Unfinished::NotRun(e) => crate::InstallError::NotRun(e),
            Unfinished::TimedOut { after } => crate::InstallError::TimedOut { after },
        })?;
    if !install.status.success() {
        return Err(crate::InstallError::Refused {
            stderr: String::from_utf8_lossy(&install.stderr).trim().to_string(),
        });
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
pub fn force_stop(serial: &str, package: &str) -> Result<(), NoAnswer> {
    let command = format!("adb -s {serial} shell am force-stop {package}");
    let out = output_within(
        crate::device_command(serial).args(["shell", "am", "force-stop", package]),
        DEVICE_BOUND,
    )
    .map_err(|e| NoAnswer::unfinished(&command, e))?;
    if out.status.success() {
        return Ok(());
    }
    Err(NoAnswer::exited(command, &out))
}

/// Whether `pidof` finds a live process of this exact name on the device.
pub fn running(serial: &str, package: &str) -> Result<bool, String> {
    let out = output_within(
        crate::device_command(serial).args(["shell", "pidof", package]),
        DEVICE_BOUND,
    )
    .map_err(|e| NoAnswer::unfinished(format!("adb -s {serial} shell pidof {package}"), e))?;
    crate::screen_state::pidof_result(&out)
        .map(|pids| !pids.is_empty())
        .ok_or_else(|| {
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
pub fn installed(serial: &str, package: &str) -> Result<bool, NoAnswer> {
    installed_from(
        output_within(
            crate::device_command(serial).args(["shell", "pm", "list", "packages", package]),
            DEVICE_BOUND,
        ),
        package,
    )
}

/// [`installed`], given the answer to `pm list packages`.
fn installed_from(
    out: Result<std::process::Output, Unfinished>,
    package: &str,
) -> Result<bool, NoAnswer> {
    let command = format!("pm list packages {package}");
    let out = out.map_err(|e| NoAnswer::unfinished(&command, e))?;
    if !out.status.success() {
        return Err(NoAnswer::exited(command, &out));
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
pub fn uninstall(serial: &str, package: &str) -> Result<(), NotRemoved> {
    let out = output_within(
        crate::device_command(serial).args(["uninstall", package]),
        crate::command_limit("uninstall"),
    )
    .map_err(|why| match why {
        Unfinished::NotRun(e) => NotRemoved::NotRun {
            package: package.to_string(),
            kind: e.kind(),
            error: e.to_string(),
        },
        Unfinished::TimedOut { after } => NotRemoved::TimedOut {
            package: package.to_string(),
            serial: serial.to_string(),
            after,
        },
    })?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() && !stdout.contains("Failure") {
        return Ok(());
    }
    let said = if stderr.trim().is_empty() {
        stdout.trim()
    } else {
        stderr.trim()
    };
    Err(NotRemoved::Refused {
        package: package.to_string(),
        serial: serial.to_string(),
        said: said.to_string(),
    })
}

/// Why a package is still on the device after `adb uninstall`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRemoved {
    /// adb could not be run on this machine.
    NotRun {
        /// The package that was to go.
        package: String,
        /// What kind of failure the system reported.
        kind: std::io::ErrorKind,
        /// The system's words for it.
        error: String,
    },
    /// adb had not ended when its time was up, and was ended.
    TimedOut {
        /// The package that was to go.
        package: String,
        /// The device asked.
        serial: String,
        /// The limit that passed.
        after: std::time::Duration,
    },
    /// adb ran, and it or the device said no.
    Refused {
        /// The package that was to go.
        package: String,
        /// The device asked.
        serial: String,
        /// The words of adb or of the device's package manager.
        said: String,
    },
}

impl std::fmt::Display for NotRemoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotRemoved::NotRun { package, error, .. } => write!(f, "uninstall {package}: {error}"),
            NotRemoved::TimedOut {
                package,
                serial,
                after,
            } => write!(
                f,
                "adb uninstall {package} did not answer in {} s on {serial}",
                after.as_secs()
            ),
            NotRemoved::Refused {
                package,
                serial,
                said,
            } => write!(f, "adb uninstall {package} failed on {serial}: {said}"),
        }
    }
}

impl std::error::Error for NotRemoved {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_link_is_one_word_for_the_device_shell() {
        assert_eq!(shell_quoted("x://h?a=1&b=2"), "'x://h?a=1&b=2'");
        assert_eq!(shell_quoted("it's"), "'it'\\''s'");
    }

    fn pm_list(code: i32, stdout: &str) -> Result<std::process::Output, Unfinished> {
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
        let unrun = installed_from(Err(std::io::Error::other("no adb").into()), pkg);
        assert!(
            unrun
                .as_ref()
                .is_err_and(|e| !e.ran() && e.to_string().contains("no adb")),
            "expected Err for an adb that did not start, got {unrun:?}"
        );
        let failed = installed_from(pm_list(1, ""), pkg);
        assert!(
            failed
                .as_ref()
                .is_err_and(|e| e.ran() && e.to_string().contains("device offline")),
            "expected Err for a non-zero pm list, got {failed:?}"
        );
        let there = format!("package:{pkg}.extra\npackage:{pkg}\n");
        assert_eq!(installed_from(pm_list(0, &there), pkg), Ok(true));
        let prefix_only = format!("package:{pkg}.extra\n");
        assert_eq!(installed_from(pm_list(0, &prefix_only), pkg), Ok(false));
    }
}
