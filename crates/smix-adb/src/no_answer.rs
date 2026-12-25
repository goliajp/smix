//! Why a one-shot adb command gave nothing to go on: whether adb ran at
//! all is kept apart from what it said when it ended in failure.

use std::process::ExitStatus;

use crate::bounded::Unfinished;

/// A one-shot adb command that did not do what it was run for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAnswer {
    /// adb could not be run on this machine.
    NotRun {
        /// The command as it is shown to a reader.
        command: String,
        /// What kind of failure the system reported.
        kind: std::io::ErrorKind,
        /// The system's words for it.
        error: String,
    },
    /// adb had not ended when its time was up, and was ended.
    TimedOut {
        /// The command as it is shown to a reader.
        command: String,
        /// The limit that passed.
        after: std::time::Duration,
    },
    /// adb ran and ended in failure: the words are adb's or the device's.
    Exited {
        /// The command as it is shown to a reader.
        command: String,
        /// How it ended.
        status: ExitStatus,
        /// What it wrote to stderr, trimmed.
        stderr: String,
    },
}

impl NoAnswer {
    /// The command could not be started.
    #[must_use]
    pub fn not_run(command: impl Into<String>, e: &std::io::Error) -> Self {
        NoAnswer::NotRun {
            command: command.into(),
            kind: e.kind(),
            error: e.to_string(),
        }
    }

    /// The command gave no output to go on.
    #[must_use]
    pub fn unfinished(command: impl Into<String>, why: Unfinished) -> Self {
        match why {
            Unfinished::NotRun(e) => Self::not_run(command, &e),
            Unfinished::TimedOut { after } => NoAnswer::TimedOut {
                command: command.into(),
                after,
            },
        }
    }

    /// The command ended in failure, with what it wrote to stderr.
    #[must_use]
    pub fn exited(command: impl Into<String>, out: &std::process::Output) -> Self {
        NoAnswer::Exited {
            command: command.into(),
            status: out.status,
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        }
    }

    /// Whether adb ran to its end: a failure after that is in adb's own
    /// words.
    #[must_use]
    pub fn ran(&self) -> bool {
        match self {
            NoAnswer::NotRun { .. } | NoAnswer::TimedOut { .. } => false,
            NoAnswer::Exited { .. } => true,
        }
    }
}

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NoAnswer::NotRun { command, error, .. } => {
                write!(f, "could not run `{command}`: {error}")
            }
            NoAnswer::TimedOut { command, after } => {
                write!(f, "`{command}` did not answer in {} s", after.as_secs())
            }
            NoAnswer::Exited {
                command,
                status,
                stderr,
            } => write!(
                f,
                "`{command}` exited {status}: {stderr}{}",
                crate::not_up_yet::said_starting(stderr)
            ),
        }
    }
}

impl std::error::Error for NoAnswer {}

impl From<NoAnswer> for String {
    fn from(e: NoAnswer) -> Self {
        e.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn the_sentence_is_the_one_each_command_wrote_before() {
        let missing = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        let not_run = NoAnswer::not_run("adb -s e shell am force-stop a.b", &missing);
        assert_eq!(
            not_run.to_string(),
            "could not run `adb -s e shell am force-stop a.b`: no such file"
        );
        assert!(!not_run.ran());
        let starting = NoAnswer::exited(
            "adb -s e shell am force-stop a.b",
            &std::process::Output {
                status: ExitStatus::from_raw(256),
                stdout: Vec::new(),
                stderr: b"cmd: Can't find service: activity\n".to_vec(),
            },
        );
        assert!(
            starting
                .to_string()
                .contains("activity. The device has not finished starting"),
            "{starting}"
        );
        let out = std::process::Output {
            status: ExitStatus::from_raw(256),
            stdout: Vec::new(),
            stderr: b"device offline\n".to_vec(),
        };
        let exited = NoAnswer::exited("pm list packages a.b", &out);
        assert_eq!(
            exited.to_string(),
            "`pm list packages a.b` exited exit status: 1: device offline"
        );
        assert!(exited.ran());
        let ran_out = NoAnswer::unfinished(
            "adb -s e shell am force-stop a.b",
            Unfinished::TimedOut {
                after: std::time::Duration::from_secs(60),
            },
        );
        assert_eq!(
            ran_out.to_string(),
            "`adb -s e shell am force-stop a.b` did not answer in 60 s"
        );
        assert!(!ran_out.ran(), "adb said nothing to go on");
    }
}
