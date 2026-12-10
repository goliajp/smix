//! The one error type every command returns.

use crate::not_for_this_kind::{NotForThisKind, Typed};
use smix_simctl::DeviceControlError;
use smix_simctl::registry::RegistryError;

#[derive(Debug)]
pub(crate) enum CliError {
    Simctl(DeviceControlError),
    Registry(RegistryError),
    /// Another live session holds the device; see `device_in_use`.
    DeviceInUse(String),
    /// A failure that says whose it is; `said` is its text for a person.
    Failed {
        said: String,
        failure: Box<crate::outcome::Failure>,
    },
    /// A typed value that cannot apply to this kind of device.
    NotForThisKind(NotForThisKind),
    Other(String),
}

impl CliError {
    /// A refusal of `typed` for the kind of device it was typed for.
    pub(crate) fn not_for_this_kind(typed: Typed, why: impl Into<String>) -> Self {
        CliError::NotForThisKind(NotForThisKind {
            typed,
            why: why.into(),
        })
    }

    /// Say the error and give the code the command exits with, and the
    /// failure to print when it carries one.
    pub(crate) fn exit(self) -> (std::process::ExitCode, Option<Box<crate::outcome::Failure>>) {
        match self {
            CliError::DeviceInUse(e) => {
                eprintln!("error: {e}");
                (
                    std::process::ExitCode::from(crate::device_in_use::EXIT_CODE),
                    None,
                )
            }
            CliError::NotForThisKind(refused) => (refused.exit(), None),
            CliError::Failed { said, failure } => {
                (crate::runner_target::fail(&said), Some(failure))
            }
            CliError::Simctl(_) | CliError::Registry(_) | CliError::Other(_) => {
                (crate::runner_target::fail(&self.to_string()), None)
            }
        }
    }
}

impl From<DeviceControlError> for CliError {
    fn from(e: DeviceControlError) -> Self {
        CliError::Simctl(e)
    }
}

impl From<RegistryError> for CliError {
    fn from(e: RegistryError) -> Self {
        CliError::Registry(e)
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CliError::Simctl(e) => write!(f, "{e}"),
            CliError::Registry(e) => write!(f, "{e}"),
            CliError::DeviceInUse(s) | CliError::Other(s) => write!(f, "{s}"),
            CliError::Failed { said, .. } => write!(f, "{said}"),
            CliError::NotForThisKind(refused) => write!(f, "{}", refused.why),
        }
    }
}

impl std::error::Error for CliError {}
