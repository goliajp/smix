//! Resolve an Android launcher through the package manager and its filter table.
//!
//! A system that is still starting answers these queries too: `cmd` exits
//! 20 naming the service it could not find, `dumpsys` says the same on
//! stderr and exits 0 with nothing on stdout, and the user passes through
//! `RUNNING_LOCKED` and `RUNNING_UNLOCKING` on every boot. None of that
//! is an app without a launcher or a credential nobody entered, so each
//! verdict here needs an answer that says it.

use std::ops::ControlFlow;

use crate::launcher::{UserState, started_users_line, user_state};
use crate::package_answer::{package_answer, resolver_table};
use crate::unlock::{credential_is_set, credential_line};
use crate::{AdbClient, AdbError, launcher_from_dumpsys, parse_resolved_activity};

/// What Android reported for the package's launch activity.
#[derive(Debug, PartialEq, Eq)]
pub enum Launcher {
    /// Activity name suitable for constructing an explicit component.
    Activity(String),
    /// The device has booted, its user is still locked and
    /// `dumpsys lock_settings` names a credential: it has not been entered
    /// since the boot.
    UserLocked,
    /// The device has booted, its user is still locked, and whether a
    /// credential is set was not read: a device without one is locked for a
    /// while on every boot too. Each query asked, with what it answered.
    LockUnread(Vec<Reading>),
    /// The package manager described the package, and no launcher appears
    /// in its activity resolver table. Each query asked, with its exit and
    /// what it answered.
    Missing(Vec<Reading>),
    /// The package manager described the package in a dump with no
    /// activity resolver table, so whether it has a launcher was not read:
    /// a dump cut short describes the package without the table too, and so
    /// does the dump of a package that is gone, which the list of installed
    /// packages tells apart. Each query asked, with its exit and what it
    /// answered.
    TableAbsent(Vec<Reading>),
    /// The package manager answered that it has no such package, or keeps a
    /// record of it and does not list it as installed. Each query asked, with its exit and what it answered.
    NotInstalled(Vec<Reading>),
    /// Nothing answered about the package, or the user is still being
    /// unlocked, or is locked with no credential to enter: the system has
    /// not finished starting. Each query asked, with what it answered.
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

#[derive(Clone, Copy)]
enum Query {
    Resolve,
    User,
    BootCompleted,
    LockSettings,
    Package,
    Listed,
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
            Self::BootCompleted => vec!["getprop", "sys.boot_completed"],
            Self::LockSettings => vec!["dumpsys", "lock_settings"],
            Self::Package => vec!["dumpsys", "package", package],
            Self::Listed => vec!["pm", "list", "packages"],
        }
    }
}

/// What `cmd` and `dumpsys` say of a service that is not registered.
const NO_SERVICE: &str = "Can't find service";

/// The first line a query wrote, stdout before stderr, quoted; `nothing`
/// when it wrote none.
fn first_line(stdout: &str, stderr: &str) -> String {
    stdout
        .lines()
        .chain(stderr.lines())
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map_or_else(|| "nothing".to_string(), |line| format!("{line:?}"))
}

/// The queries asked so far that did not settle the lookup, each marked
/// when it exited 0 and its answer does not say so.
struct Lookup<'a> {
    package: &'a str,
    readings: Vec<(Reading, bool)>,
}

impl Lookup<'_> {
    fn note(&mut self, query: Query, answer: String) {
        self.noted(query, answer, true);
    }

    fn noted(&mut self, query: Query, answer: String, exit_unsaid: bool) {
        let query = query.args(self.package).join(" ");
        self.readings.push((Reading { query, answer }, exit_unsaid));
    }

    fn unsettled(&mut self, verdict: fn(Vec<Reading>) -> Launcher) -> ControlFlow<Launcher, Query> {
        let readings = std::mem::take(&mut self.readings);
        ControlFlow::Break(verdict(readings.into_iter().map(|(r, _)| r).collect()))
    }

    fn not_started(&mut self) -> ControlFlow<Launcher, Query> {
        self.unsettled(Launcher::NotStarted)
    }

    /// The package table's answer, and a verdict read from it with every
    /// query's exit said.
    fn settled(
        &mut self,
        stdout: &str,
        stderr: &str,
        key: &str,
        verdict: fn(Vec<Reading>) -> Launcher,
    ) -> ControlFlow<Launcher, Query> {
        let answer = package_answer(stdout, stderr, key);
        self.noted(Query::Package, answer, false);
        self.exits_said(verdict)
    }

    /// A verdict read with every query's exit said.
    fn exits_said(
        &mut self,
        verdict: fn(Vec<Reading>) -> Launcher,
    ) -> ControlFlow<Launcher, Query> {
        let readings = std::mem::take(&mut self.readings);
        ControlFlow::Break(verdict(
            readings
                .into_iter()
                .map(|(r, unsaid)| Reading {
                    answer: if unsaid {
                        format!("exit 0 with {}", r.answer)
                    } else {
                        r.answer
                    },
                    ..r
                })
                .collect(),
        ))
    }

    /// Take one query's answer: the verdict, or the next query.
    ///
    /// A non-zero exit is an answer for the resolver and the user service
    /// (the package table can still say), for the lock settings (whether a
    /// credential is set was then not read), for the list of packages (the
    /// table stays unread), and for the package table when it is the service
    /// saying it is not there. Any other failure of the
    /// last query, and every failure to run adb at all, is the caller's.
    fn take(
        &mut self,
        query: Query,
        answer: Result<(String, String), AdbError>,
    ) -> Result<ControlFlow<Launcher, Query>, AdbError> {
        use ControlFlow::{Break, Continue};
        let answer = answer.map_err(|e| match e {
            // a service not up yet is an answer here, as any exit is
            AdbError::Starting {
                subcommand,
                serial,
                code,
                stderr,
            } => AdbError::NonZeroExit {
                subcommand,
                serial: Some(serial),
                code,
                stderr,
            },
            other => other,
        });
        let (stdout, stderr) = match (query, answer) {
            (
                Query::Resolve | Query::User | Query::LockSettings | Query::Listed,
                Err(AdbError::NonZeroExit { code, stderr, .. }),
            ) => {
                self.noted(
                    query,
                    format!("exit {code} with {}", first_line("", &stderr)),
                    false,
                );
                return Ok(match query {
                    Query::Resolve => Continue(Query::User),
                    Query::LockSettings => self.unsettled(Launcher::LockUnread),
                    Query::Listed => self.exits_said(Launcher::TableAbsent),
                    Query::User | Query::BootCompleted | Query::Package => Continue(Query::Package),
                });
            }
            (Query::Package, Err(AdbError::NonZeroExit { code, stderr, .. }))
                if stderr.contains(NO_SERVICE) =>
            {
                self.noted(
                    query,
                    format!("exit {code} with {}", first_line("", &stderr)),
                    false,
                );
                return Ok(self.not_started());
            }
            (
                Query::Resolve
                | Query::User
                | Query::BootCompleted
                | Query::LockSettings
                | Query::Package
                | Query::Listed,
                answer,
            ) => answer?,
        };
        Ok(match query {
            Query::Resolve => match parse_resolved_activity(&stdout, self.package) {
                Some(activity) => Break(Launcher::Activity(activity)),
                None => {
                    self.note(query, first_line(&stdout, &stderr));
                    Continue(Query::User)
                }
            },
            Query::User => {
                let line = started_users_line(&stdout)
                    .map_or_else(|| first_line(&stdout, &stderr), |line| format!("{line:?}"));
                self.note(query, line);
                match user_state(&stdout) {
                    Some(UserState::Booting | UserState::Unlocking) => self.not_started(),
                    Some(UserState::Locked) => Continue(Query::BootCompleted),
                    Some(UserState::Unlocked) | None => Continue(Query::Package),
                }
            }
            Query::BootCompleted => {
                self.note(query, first_line(&stdout, &stderr));
                if stdout.trim() == "1" {
                    Continue(Query::LockSettings)
                } else {
                    self.not_started()
                }
            }
            Query::LockSettings => {
                let line = credential_line(&stdout)
                    .map_or_else(|| first_line(&stdout, &stderr), |line| format!("{line:?}"));
                self.note(query, line);
                match credential_is_set(&stdout) {
                    Some(true) => Break(Launcher::UserLocked),
                    Some(false) => self.not_started(),
                    None => self.unsettled(Launcher::LockUnread),
                }
            }
            Query::Package => {
                if let Some(activity) = launcher_from_dumpsys(&stdout, self.package) {
                    Break(Launcher::Activity(activity))
                } else if let Some(entry) = describes(&stdout, self.package) {
                    if resolver_table(&stdout).is_some() {
                        self.settled(&stdout, &stderr, entry, Launcher::Missing)
                    } else {
                        let answer = package_answer(&stdout, &stderr, entry);
                        self.noted(query, answer, false);
                        Continue(Query::Listed)
                    }
                } else if let Some(line) = lacks(&stdout, self.package) {
                    self.settled(&stdout, &stderr, line, Launcher::NotInstalled)
                } else {
                    self.note(query, first_line(&stdout, &stderr));
                    self.not_started()
                }
            }
            Query::Listed => {
                let (said, verdict) = installed_by_the_list(&stdout, &stderr, self.package);
                self.noted(query, said, false);
                self.exits_said(verdict)
            }
        })
    }
}

/// Whether `dumpsys package <pkg>` described the package: its
/// `Package [<pkg>] (<id>):` entry under `Packages:`, that line when it did.
fn describes<'a>(dumpsys_package: &'a str, package: &str) -> Option<&'a str> {
    let entry = format!("Package [{package}] ");
    dumpsys_package
        .lines()
        .find(|line| line.trim_start().starts_with(&entry))
}

/// What `pm list packages` says of `package`, and the verdict on a package
/// described without an activity table. Only a list that names `android`,
/// the package every device has, says that another is not installed.
fn installed_by_the_list(
    stdout: &str,
    stderr: &str,
    package: &str,
) -> (String, fn(Vec<Reading>) -> Launcher) {
    let names: Vec<&str> = stdout
        .lines()
        .filter_map(|line| line.trim().strip_prefix("package:"))
        .collect();
    let among = |is: &str| format!("exit 0 with {} packages, {package:?} {is}", names.len());
    if names.contains(&package) {
        (among("among them"), Launcher::TableAbsent)
    } else if names.contains(&"android") {
        (among("not among them"), Launcher::NotInstalled)
    } else {
        let said = format!("exit 0 with {}", first_line(stdout, stderr));
        (said, Launcher::TableAbsent)
    }
}

/// Whether `dumpsys package <pkg>` said it has no such package, the line
/// that says so when it did.
fn lacks<'a>(dumpsys_package: &'a str, package: &str) -> Option<&'a str> {
    let line = format!("Unable to find package: {package}");
    dumpsys_package.lines().find(|l| l.trim() == line)
}

impl AdbClient {
    /// Resolve the launcher using this client's binary and device.
    pub async fn lookup_launcher(&self, serial: &str, package: &str) -> Result<Launcher, AdbError> {
        let mut lookup = Lookup {
            package,
            readings: Vec::new(),
        };
        let mut query = Query::Resolve;
        loop {
            let answer = self
                .run_capture(Some(serial), "shell", &query.args(package))
                .await;
            match lookup.take(query, answer)? {
                ControlFlow::Break(result) => return Ok(result),
                ControlFlow::Continue(next) => query = next,
            }
        }
    }
}

/// Resolve the launcher for the synchronous Android runner lifecycle.
pub fn lookup_launcher(serial: &str, package: &str) -> Result<Launcher, AdbError> {
    let mut lookup = Lookup {
        package,
        readings: Vec::new(),
    };
    let mut query = Query::Resolve;
    loop {
        let answer = crate::binary::shell_said(serial, &query.args(package));
        match lookup.take(query, answer)? {
            ControlFlow::Break(result) => return Ok(result),
            ControlFlow::Continue(next) => query = next,
        }
    }
}

#[cfg(test)]
#[path = "launcher_lookup_sync_tests.rs"]
mod sync_tests;
