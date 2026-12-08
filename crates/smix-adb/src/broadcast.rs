//! Package-scoped Android broadcasts with string extras.
use crate::packages::shell_quoted;
use crate::{AdbClient, AdbError};

/// FCM delivery on an emulator requires the root shell; debug receivers use adb's shell.
pub enum BroadcastSender {
    Shell,
    Root,
}

impl AdbClient {
    /// Query the exact package and action and require a receiver component in the answer.
    pub async fn has_broadcast_receiver(
        &self,
        serial: &str,
        package: &str,
        action: &str,
    ) -> Result<bool, AdbError> {
        let out = self
            .shell(
                serial,
                &[
                    "cmd",
                    "package",
                    "query-receivers",
                    "--brief",
                    "-a",
                    &shell_quoted(action),
                    "-p",
                    &shell_quoted(package),
                ],
            )
            .await?;
        receiver_found(&out, package).ok_or_else(|| AdbError::Malformed {
            subcommand: "shell cmd package query-receivers".into(),
            detail: format!(
                "{serial}: expected a receiver for {package} or an empty receiver list, got {out:?}"
            ),
        })
    }

    /// Check the effective UID of a command launched with the emulator's su.
    pub async fn root_shell_uid(&self, serial: &str) -> Result<u32, AdbError> {
        let out = self.shell(serial, &["su", "0", "id", "-u"]).await?;
        out.trim().parse().map_err(|_| AdbError::Malformed {
            subcommand: "shell su 0 id -u".into(),
            detail: format!("{serial}: expected a UID, got {out:?}"),
        })
    }

    /// Send one intent and require am's completion line before reporting delivery.
    pub async fn broadcast_strings(
        &self,
        serial: &str,
        package: &str,
        action: &str,
        sender: BroadcastSender,
        extras: &[(&str, &str)],
    ) -> Result<(), AdbError> {
        let mut args = Vec::new();
        if matches!(sender, BroadcastSender::Root) {
            args.extend(["su".to_string(), "0".to_string()]);
        }
        args.extend([
            "am".into(),
            "broadcast".into(),
            "-a".into(),
            shell_quoted(action),
            "-p".into(),
            shell_quoted(package),
        ]);
        for &(key, value) in extras {
            args.extend(["--es".into(), shell_quoted(key), shell_quoted(value)]);
        }
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        let out = self.shell(serial, &args).await?;
        if out.lines().any(|line| {
            line.trim()
                .strip_prefix("Broadcast completed: result=")
                .is_some_and(|result| {
                    result
                        .split(',')
                        .next()
                        .is_some_and(|code| code.parse::<i32>().is_ok())
                })
        }) {
            Ok(())
        } else {
            Err(AdbError::Malformed {
                subcommand: "shell am broadcast".into(),
                detail: format!("{serial}: {out:?}"),
            })
        }
    }
}

fn receiver_found(out: &str, package: &str) -> Option<bool> {
    if matches!(out.trim(), "No receivers found" | "0 receivers found:") {
        return Some(false);
    }
    let found = out
        .lines()
        .filter_map(|line| line.trim().split_once('/'))
        .any(|(pkg, class)| {
            pkg == package
                && class.trim_start_matches('.').split('.').all(|part| {
                    !part.is_empty()
                        && part
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
                })
                && !class.starts_with("..")
        });
    found.then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_receiver_is_found_by_its_component_name() {
        let pkg = "dev.smix.fixture";
        assert_eq!(
            receiver_found(
                "1 receivers found:\n  Receiver #0:\n    dev.smix.fixture/.PushReceiver\n",
                pkg
            ),
            Some(true)
        );
        assert_eq!(
            receiver_found("dev.smix.fixture/vendor.Service$Receiver", pkg),
            Some(true)
        );
        assert_eq!(receiver_found("No receivers found\n", pkg), Some(false));
        for bad in [
            "",
            "error reading /data/system/packages.xml",
            "dev.smix.other/.Receiver",
            "dev.smix.fixture/..",
            "dev.smix.fixture/.Receiver failed",
        ] {
            assert_eq!(receiver_found(bad, pkg), None, "{bad}");
        }
    }
}
