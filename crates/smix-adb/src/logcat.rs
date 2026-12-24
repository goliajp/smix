//! Android package identity and arguments for reading logcat.
use crate::{AdbClient, AdbError};

/// Layout of each log record written by adb.
#[derive(Debug, Default, Clone, Copy)]
pub enum LogFormat {
    /// Include time, process and thread for the CLI.
    #[default]
    Threadtime,
    /// Print the short tag and message consumed by a flow.
    Brief,
}

/// Filters and output layout for a device log.
#[derive(Debug, Default)]
pub struct Logcat<'a> {
    /// Output format consumed by the caller.
    pub format: LogFormat,
    /// Epoch timestamp understood by logcat.
    pub since: Option<&'a str>,
    /// Full Android UID, including the user component.
    pub uid: Option<u32>,
    /// Regular expression passed to logcat.
    pub grep: Option<&'a str>,
    /// Minimum Android log priority.
    pub level: Option<char>,
    /// Stream new lines after the starting point.
    pub follow: bool,
}

impl Logcat<'_> {
    /// Prepare a device log command after checking that the selected adb starts.
    pub fn command(&self, serial: &str) -> Result<std::process::Command, String> {
        let mut command = crate::std_command()?;
        command.args(self.args(serial));
        smix_lease::reach::may_run(&command).map_err(|e| e.to_string())?;
        Ok(command)
    }

    /// Arguments following the adb executable, including the selected serial.
    pub fn args(&self, serial: &str) -> Vec<String> {
        let layout = match self.format {
            LogFormat::Threadtime => "threadtime",
            LogFormat::Brief => "brief",
        };
        let mut args = ["-s", serial, "logcat", "-v", layout]
            .map(String::from)
            .to_vec();
        if !self.follow {
            args.push("-d".into());
        }
        if let Some(start) = self.since.or(self.follow.then_some("1")) {
            args.extend(["-T".into(), start.into()]);
        }
        if let Some(uid) = self.uid {
            args.push(format!("--uid={uid}"));
        }
        if let Some(pattern) = self.grep {
            args.extend(["-e".into(), pattern.into()]);
        }
        if let Some(level) = self.level {
            args.push(format!("*:{level}"));
        }
        args
    }
}

/// Live log source for a flow after the package UID has been resolved.
pub fn app_stream(serial: &str, uid: u32) -> (String, Vec<String>) {
    let log = Logcat {
        format: LogFormat::Brief,
        uid: Some(uid),
        follow: true,
        ..Default::default()
    };
    (crate::adb_path().0.display().to_string(), log.args(serial))
}

const LIST: &str = "shell pm list packages --user current -U";

/// Resolve an exact package for the foreground Android user.
/// An absent package has no log source. A failed query or malformed UID is an error.
impl AdbClient {
    /// Query the package manager on the selected device.
    pub async fn package_uid(&self, serial: &str, package: &str) -> Result<Option<u32>, AdbError> {
        let listing = self
            .shell(
                serial,
                &["pm", "list", "packages", "--user", "current", "-U"],
            )
            .await?;
        parse_uid(&listing, package)
    }
}

fn parse_uid(listing: &str, package: &str) -> Result<Option<u32>, AdbError> {
    let mut uid = None;
    for row in listing.lines() {
        let mut fields = row.split_whitespace();
        if fields.next().and_then(|s| s.strip_prefix("package:")) != Some(package) {
            continue;
        }
        let malformed = || AdbError::Malformed {
            subcommand: LIST.into(),
            detail: format!(
                "expected one UID for {package} in the current Android user, got {row:?}"
            ),
        };
        let n = fields
            .next()
            .and_then(|s| s.strip_prefix("uid:"))
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(malformed)?;
        if fields.next().is_some() || uid.is_some_and(|previous| previous != n) {
            return Err(malformed());
        }
        uid = Some(n);
    }
    Ok(uid)
}
