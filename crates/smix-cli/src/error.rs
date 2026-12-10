//! The one error type every command returns.

use crate::not_for_this_kind::{NotForThisKind, Typed};
use crate::outcome::Failure;
use smix_error::{Cause, FailureCode};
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
        failure: Box<Failure>,
    },
    /// A typed value that cannot apply to this kind of device.
    NotForThisKind(NotForThisKind),
    /// A sentence with nobody named: printed as `unknown`, see [`NOT_JUDGED`].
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

    /// A failure the command names itself: `said`, and whose it is.
    pub(crate) fn said(cause: Cause, said: impl Into<String>) -> Self {
        let said = said.into();
        CliError::Failed {
            failure: Box::new(Failure::said(cause, FailureCode::DriverError, said.clone())),
            said,
        }
    }

    /// A place of this machine's that could not be found, read or written.
    pub(crate) fn host(said: impl Into<String>) -> Self {
        Self::said(Cause::Host, said)
    }

    /// Say the error and give the code the command exits with, and the
    /// failure to print.
    pub(crate) fn exit(self) -> (std::process::ExitCode, Option<Box<Failure>>) {
        let fail = crate::runner_target::fail;
        match self {
            CliError::DeviceInUse(e) => {
                eprintln!("error: {e}");
                // somebody else on this machine holds it
                let failure = Failure::said(Cause::Host, FailureCode::DriverError, e);
                (
                    std::process::ExitCode::from(crate::device_in_use::EXIT_CODE),
                    Some(Box::new(failure)),
                )
            }
            CliError::NotForThisKind(refused) => {
                (refused.exit(), Some(Box::new(refused.failure())))
            }
            CliError::Failed { said, failure } => (fail(&said), Some(failure)),
            CliError::Simctl(e) => {
                let said = e.to_string();
                let failure = Failure::said(simctl_cause(&e), simctl_code(&e), simctl_message(&e));
                (fail(&said), Some(Box::new(failure)))
            }
            CliError::Registry(e) => {
                let said = e.to_string();
                let failure =
                    Failure::said(registry_cause(&e), FailureCode::DriverError, said.clone());
                (fail(&said), Some(Box::new(failure)))
            }
            CliError::Other(said) => {
                use crate::runner_target::unanswered;
                // no runner answering is the one bare sentence whose party
                // is known: the exit code is read from the same words
                let (cause, message) = if unanswered::said_by(&said) {
                    (unanswered::CAUSE, said.clone())
                } else {
                    (Cause::Unknown, format!("{said} ({NOT_JUDGED})"))
                };
                let failure = Failure::said(cause, FailureCode::DriverError, message);
                (fail(&said), Some(Box::new(failure)))
            }
        }
    }
}

/// What the message of a bare sentence ends with: the evidence missing is
/// the command's own word on whose failure it is.
pub(crate) const NOT_JUDGED: &str = "this command does not yet say whose failure this is";

/// What the message of a tool's non-zero exit ends with.
pub(crate) const EXIT_DOES_NOT_SAY: &str = "the tool's exit code and stderr are all there is, and smix does not read whose failure they name";

/// Whose failure a device tool's error is, as far as the error itself says.
fn simctl_cause(e: &DeviceControlError) -> Cause {
    use DeviceControlError as E;
    match e {
        // the tool could not be started, did not come back, or a file of
        // the machine's could not be removed
        E::Spawn(_) | E::Timeout { .. } | E::CaptureBackpressure { .. } | E::PosterStore { .. } => {
            Cause::Host
        }
        // the caller named an app or a value this device does not have
        E::AppNotInstalled { .. } | E::NotForThisKind { .. } => Cause::Flow,
        E::DeviceLocked { .. }
        | E::DeviceStarting { .. }
        | E::NotApplied { .. }
        | E::Posture { .. } => Cause::Device,
        E::NoLauncher { .. } => Cause::App,
        // the tool answered and smix could not read the answer
        E::Malformed { .. } => Cause::Smix,
        // the enum is open: a variant added later is not judged here
        E::NonZeroExit { .. } | _ => Cause::Unknown,
    }
}

fn simctl_code(e: &DeviceControlError) -> FailureCode {
    match e {
        DeviceControlError::CaptureBackpressure { .. } => FailureCode::CaptureBackpressure,
        _ => FailureCode::DriverError,
    }
}

fn simctl_message(e: &DeviceControlError) -> String {
    match simctl_cause(e) {
        Cause::Unknown => format!("{e} ({EXIT_DOES_NOT_SAY})"),
        Cause::Smix | Cause::App | Cause::Server | Cause::Host | Cause::Device | Cause::Flow => {
            e.to_string()
        }
    }
}

/// Whose failure a registry error is.
fn registry_cause(e: &RegistryError) -> Cause {
    match e {
        // a file on this machine that cannot be read, or two that disagree
        RegistryError::Io { .. }
        | RegistryError::Malformed { .. }
        | RegistryError::Diverged { .. } => Cause::Host,
        // the caller named a device nobody registered
        RegistryError::UnknownDevice { .. } => Cause::Flow,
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

#[cfg(test)]
mod unjudged;

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kind of error, built once.
    fn one_of_each() -> Vec<CliError> {
        vec![
            CliError::Simctl(DeviceControlError::Timeout {
                subcommand: "simctl boot".into(),
                ms: 1,
            }),
            CliError::Registry(RegistryError::UnknownDevice {
                device_ref: "made-up".into(),
                known: Vec::new(),
            }),
            CliError::DeviceInUse("held".into()),
            CliError::Failed {
                said: "said".into(),
                failure: Box::new(Failure::said(
                    Cause::App,
                    FailureCode::NotVisible,
                    "said".into(),
                )),
            },
            CliError::not_for_this_kind(Typed::BootFlag, "not here"),
            CliError::Other("a sentence".into()),
        ]
    }

    #[test]
    fn every_error_ends_in_a_failure_and_only_a_bare_sentence_is_not_judged() {
        let mut judged = 0;
        let all = one_of_each();
        assert_eq!(all.len(), 6);
        for e in all {
            // one arm a variant, so a new variant is a compile error here
            let cause = match &e {
                CliError::Simctl(_) | CliError::DeviceInUse(_) => Cause::Host,
                CliError::Registry(_) | CliError::NotForThisKind(_) => Cause::Flow,
                CliError::Failed { .. } => Cause::App,
                CliError::Other(_) => Cause::Unknown,
            };
            let (_, failure) = e.exit();
            let failure = failure.expect("every error prints a failure");
            assert_eq!(failure.cause(), cause);
            assert_eq!(
                failure.message().ends_with(&format!("({NOT_JUDGED})")),
                cause == Cause::Unknown
            );
            judged += usize::from(cause != Cause::Unknown);
        }
        assert_eq!(judged, 5);
    }

    #[test]
    fn a_failure_the_command_names_keeps_its_sentence_and_its_cause() {
        let (_, named) = CliError::host("no place for the ledgers").exit();
        let named = named.expect("a failure");
        assert_eq!(named.cause(), Cause::Host);
        assert_eq!(named.message(), "no place for the ledgers");
        let (_, typed) = CliError::said(Cause::Flow, "not a port").exit();
        assert_eq!(typed.expect("a failure").cause(), Cause::Flow);
    }

    #[test]
    fn a_tool_s_error_says_whose_failure_it_is() {
        use std::time::Duration;
        let spawn = DeviceControlError::Spawn(std::io::Error::other("no such tool"));
        assert_eq!(simctl_cause(&spawn), Cause::Host);
        let typed = DeviceControlError::NotForThisKind { why: "no".into() };
        assert_eq!(simctl_cause(&typed), Cause::Flow);
        let locked = DeviceControlError::DeviceLocked {
            bundle_id: "a.b".into(),
            udid: "made-up".into(),
        };
        assert_eq!(simctl_cause(&locked), Cause::Device);
        assert_eq!(simctl_message(&locked), locked.to_string());
        let paced = DeviceControlError::CaptureBackpressure {
            retry_after: Duration::from_millis(1),
        };
        assert_eq!(simctl_cause(&paced), Cause::Host);
        assert_eq!(simctl_code(&paced), FailureCode::CaptureBackpressure);
        let exited = DeviceControlError::non_zero_exit("simctl terminate", 3, "refused");
        assert_eq!(simctl_cause(&exited), Cause::Unknown);
        assert_eq!(simctl_code(&exited), FailureCode::DriverError);
        assert!(simctl_message(&exited).ends_with(&format!("({EXIT_DOES_NOT_SAY})")));
    }

    #[test]
    fn a_registry_error_is_the_host_s_unless_the_name_is_unknown() {
        let io = RegistryError::Io {
            path: "p".into(),
            source: std::io::Error::other("no"),
        };
        assert_eq!(registry_cause(&io), Cause::Host);
        let malformed = RegistryError::Malformed {
            path: "p".into(),
            detail: "d".into(),
        };
        assert_eq!(registry_cause(&malformed), Cause::Host);
        let unknown = RegistryError::UnknownDevice {
            device_ref: "made-up".into(),
            known: Vec::new(),
        };
        assert_eq!(registry_cause(&unknown), Cause::Flow);
    }
}
