//! Resolve an Android launcher through the package manager and its filter table.

use std::ops::ControlFlow;

use crate::{AdbClient, AdbError, launcher_from_dumpsys, parse_resolved_activity, user_is_locked};

/// What Android reported for the package's launch activity.
#[derive(Debug, PartialEq, Eq)]
pub enum Launcher {
    /// Activity name suitable for constructing an explicit component.
    Activity(String),
    /// The current user has not been unlocked since boot.
    UserLocked,
    /// No launcher appears in the package's activity resolver table.
    Missing,
}

enum Query {
    Resolve,
    User,
    Package,
}

impl Query {
    fn args<'a>(&self, package: &'a str) -> Vec<&'a str> {
        match self {
            Self::Resolve => vec![
                "cmd",
                "package",
                "resolve-activity",
                "--brief",
                "-c",
                "android.intent.category.LAUNCHER",
                package,
            ],
            Self::User => vec!["dumpsys", "user"],
            Self::Package => vec!["dumpsys", "package", package],
        }
    }

    fn answer(
        self,
        package: &str,
        answer: Result<String, AdbError>,
    ) -> Result<ControlFlow<Launcher, Self>, AdbError> {
        use ControlFlow::{Break, Continue};
        // A failed resolver or unavailable user service can still be followed
        // by a usable package table. Preserve the last query's failure.
        let text = match answer {
            Err(AdbError::NonZeroExit { .. }) if matches!(self, Self::Resolve) => {
                return Ok(Continue(Self::User));
            }
            Err(AdbError::NonZeroExit { .. }) if matches!(self, Self::User) => {
                return Ok(Continue(Self::Package));
            }
            result => result?,
        };
        Ok(match self {
            Self::Resolve => match parse_resolved_activity(&text, package) {
                Some(activity) => Break(Launcher::Activity(activity)),
                None => Continue(Self::User),
            },
            Self::User if user_is_locked(&text) == Some(true) => Break(Launcher::UserLocked),
            Self::User => Continue(Self::Package),
            Self::Package => Break(
                launcher_from_dumpsys(&text, package).map_or(Launcher::Missing, Launcher::Activity),
            ),
        })
    }
}

impl AdbClient {
    /// Resolve the launcher using this client's binary and device.
    pub async fn lookup_launcher(&self, serial: &str, package: &str) -> Result<Launcher, AdbError> {
        let mut query = Query::Resolve;
        loop {
            let answer = self.shell(serial, &query.args(package)).await;
            match query.answer(package, answer)? {
                ControlFlow::Break(result) => return Ok(result),
                ControlFlow::Continue(next) => query = next,
            }
        }
    }
}

/// Resolve the launcher for the synchronous Android runner lifecycle.
pub fn lookup_launcher(serial: &str, package: &str) -> Result<Launcher, AdbError> {
    let mut query = Query::Resolve;
    loop {
        let args = query.args(package);
        let out = crate::device_command(serial)
            .arg("shell")
            .args(&args)
            .output()?;
        let answer = if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(AdbError::NonZeroExit {
                subcommand: format!("shell {}", args.join(" ")),
                serial: Some(serial.to_owned()),
                code: out.status.code().unwrap_or(-1),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            })
        };
        match query.answer(package, answer)? {
            ControlFlow::Break(result) => return Ok(result),
            ControlFlow::Continue(next) => query = next,
        }
    }
}
