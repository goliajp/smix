//! The one error type every command returns.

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
    Other(String),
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
        }
    }
}

impl std::error::Error for CliError {}
