//! Why a one-shot adb command a runner's bring-up runs did not do what it
//! was run for: whether adb ran at all is kept apart from what it said
//! when it ended in failure, and from an adb that did not end in its time.

use std::time::Duration;

/// Why `adb install` did not install the test APK.
#[derive(Debug)]
pub enum InstallError {
    /// adb could not be run on this machine.
    NotRun(std::io::Error),
    /// adb had not ended when its time was up, and was ended.
    TimedOut {
        /// The limit that passed.
        after: Duration,
    },
    /// adb ran and refused: the words are adb's or the device's.
    Refused {
        /// What it wrote to stderr, trimmed.
        stderr: String,
    },
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InstallError::NotRun(e) => write!(f, "adb install: {e}"),
            InstallError::TimedOut { after } => {
                write!(f, "adb install did not answer in {} s", after.as_secs())
            }
            InstallError::Refused { stderr } => write!(f, "adb install failed: {stderr}"),
        }
    }
}

impl std::error::Error for InstallError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            InstallError::NotRun(e) => Some(e),
            InstallError::TimedOut { .. } | InstallError::Refused { .. } => None,
        }
    }
}

/// Why `adb forward` did not forward a host port.
#[derive(Debug)]
pub enum ForwardError {
    /// adb could not be run on this machine.
    NotRun(std::io::Error),
    /// adb had not ended when its time was up, and was ended.
    TimedOut {
        /// The host side, as `tcp:<port>`.
        host: String,
        /// The device side, as `tcp:<port>`.
        device: String,
        /// The limit that passed.
        after: Duration,
    },
    /// adb ran and refused: the words are adb's.
    Refused {
        /// The host side, as `tcp:<port>`.
        host: String,
        /// The device side, as `tcp:<port>`.
        device: String,
        /// What it wrote to stderr, trimmed.
        stderr: String,
    },
}

impl std::fmt::Display for ForwardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ForwardError::NotRun(e) => write!(f, "adb forward: {e}"),
            ForwardError::TimedOut {
                host,
                device,
                after,
            } => write!(
                f,
                "adb forward {host} {device} did not answer in {} s",
                after.as_secs()
            ),
            ForwardError::Refused {
                host,
                device,
                stderr,
            } => write!(f, "adb forward {host} {device} failed: {stderr}"),
        }
    }
}

impl std::error::Error for ForwardError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ForwardError::NotRun(e) => Some(e),
            ForwardError::TimedOut { .. } | ForwardError::Refused { .. } => None,
        }
    }
}

/// Why `am start` did not start a launcher activity.
#[derive(Debug)]
pub enum LaunchError {
    /// adb could not be run on this machine.
    NotRun {
        /// The component asked for, `<package>/<activity>`.
        component: String,
        /// What the system said.
        error: std::io::Error,
    },
    /// adb had not ended when its time was up, and was ended.
    TimedOut {
        /// The component asked for, `<package>/<activity>`.
        component: String,
        /// The limit that passed.
        after: Duration,
    },
    /// `am start` refused, in the words of the device's activity manager
    /// or of adb.
    Refused {
        /// The component asked for, `<package>/<activity>`.
        component: String,
        /// The stream that carried the refusal, trimmed.
        detail: String,
    },
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LaunchError::NotRun { component, error } => {
                write!(f, "adb shell am start {component}: {error}")
            }
            LaunchError::TimedOut { component, after } => write!(
                f,
                "adb shell am start {component} did not answer in {} s",
                after.as_secs()
            ),
            LaunchError::Refused { component, detail } => {
                write!(
                    f,
                    "am start {component} was refused: {detail}{}",
                    crate::not_up_yet::said_starting(detail)
                )
            }
        }
    }
}

impl std::error::Error for LaunchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LaunchError::NotRun { error, .. } => Some(error),
            LaunchError::TimedOut { .. } | LaunchError::Refused { .. } => None,
        }
    }
}
