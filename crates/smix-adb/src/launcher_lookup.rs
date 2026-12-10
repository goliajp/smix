//! Resolve an Android launcher through the package manager and its filter table.

use std::ops::ControlFlow;

use crate::{AdbClient, AdbError, launcher_from_dumpsys, parse_resolved_activity, user_is_locked};

/// What Android reported for the package's launch activity.
#[derive(Debug, PartialEq, Eq)]
pub enum Launcher {
    /// Activity name suitable for constructing an explicit component.
    Activity(String),
    /// The device has booted and its user is still locked: a credential is
    /// set and has not been entered since the boot.
    UserLocked,
    /// The package manager described the package, and no launcher appears
    /// in its activity resolver table.
    Missing,
    /// The package manager answered that it has no such package.
    NotInstalled,
    /// Nothing answered about the package, or the user is still being
    /// unlocked: the system has not finished starting. Each query asked,
    /// with what it answered.
    NotStarted(Vec<Reading>),
}

/// One device query and what came back, for a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// The shell command, as run on the device.
    pub query: String,
    /// What it answered: its first line, `nothing`, or its exit code and
    /// first line of stderr.
    pub answer: String,
}

impl Reading {
    /// The readings as one clause: which query got which answer.
    #[must_use]
    pub fn said(readings: &[Reading]) -> String {
        let said: Vec<String> = readings
            .iter()
            .map(|r| format!("`{}` answered {}", r.query, r.answer))
            .collect();
        said.join("; ")
    }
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
        let answer = crate::binary::shell_output(serial, &args);
        match query.answer(package, answer)? {
            ControlFlow::Break(result) => return Ok(result),
            ControlFlow::Continue(next) => query = next,
        }
    }
}
