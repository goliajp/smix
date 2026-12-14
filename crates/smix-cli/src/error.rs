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
    /// No runner answered on the port the command dialled: the one error a
    /// command exits 6 for. Built from the runner client's typed error and
    /// never from a sentence, which carries what the caller typed.
    NoRunnerAnswered {
        said: String,
        failure: Box<Failure>,
    },
    /// The runner took the request and closed the connection without
    /// answering it: it stopped mid-request. Exit 6 as for
    /// [`CliError::NoRunnerAnswered`], read from the same typed error;
    /// the failure keeps the cause that error names.
    RunnerHungUp {
        said: String,
        failure: Box<Failure>,
    },
    /// A sentence of another program or of the system with nothing in it
    /// to branch on: printed as `unknown`. Only [`CliError::unjudged`]
    /// builds one.
    Unjudged(String),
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

    /// A runner client's error, said as `said`: the one of a runner that
    /// never answered when the error is that type, and otherwise a failure
    /// of whoever the one translation of a transport error names, with what to look at next.
    pub(crate) fn runner(e: &smix_driver::RunnerTransportError, said: impl Into<String>) -> Self {
        if smix_driver::no_runner_answered(e) {
            Self::no_runner_answered(said)
        } else if smix_driver::the_runner_hung_up(e) {
            Self::hung_up(smix_driver::transport_cause(e), said)
        } else {
            Self::said(smix_driver::transport_cause(e), e.and_what_next(said))
        }
    }

    /// A driver's failure, said as `said` with nothing else of it printed:
    /// the one of a runner that never answered when the driver marked it so.
    pub(crate) fn driver(
        failure: &smix_selector_resolver::failure::ExpectationFailure,
        said: impl Into<String>,
    ) -> Self {
        if failure.no_runner_answered {
            Self::no_runner_answered(said)
        } else if failure.runner_hung_up {
            Self::hung_up(failure.cause, said)
        } else {
            Self::said(failure.cause, said)
        }
    }

    /// No runner answered on the port, said as `said`.
    pub(crate) fn no_runner_answered(said: impl Into<String>) -> Self {
        let said = said.into();
        CliError::NoRunnerAnswered {
            failure: Box::new(Failure::said(
                crate::runner_target::unanswered::CAUSE,
                FailureCode::DriverError,
                said.clone(),
            )),
            said,
        }
    }

    /// A runner that hung up on the request, said as `said`: the failure of
    /// `cause`, which the transport error named.
    pub(crate) fn hung_up(cause: Cause, said: impl Into<String>) -> Self {
        let said = said.into();
        let failure = Failure::said(cause, FailureCode::DriverError, said.clone());
        CliError::RunnerHungUp {
            failure: Box::new(failure),
            said,
        }
    }

    /// A failure nothing at the place can judge: `lacking` names the
    /// evidence that would say whose it is.
    pub(crate) fn unjudged(lacking: &'static str, said: impl Into<String>) -> Self {
        debug_assert!(!lacking.is_empty(), "what is lacking is named");
        CliError::Unjudged(said.into())
    }

    /// This failure with `steps` beside it: a failure built from several
    /// failed steps is the first one's, and each keeps its own cause there.
    ///
    /// # Panics
    ///
    /// On an error that is not a failure a command names itself or leaves
    /// unjudged: a mistake in the command.
    pub(crate) fn with_steps(self, steps: &[FailedStep]) -> Self {
        let own = steps::listed(steps);
        match self {
            CliError::Failed { said, failure } => CliError::Failed {
                said,
                failure: Box::new(failure.with(own)),
            },
            // still unknown: printed as the unjudged error is, with the steps
            CliError::Unjudged(said) => CliError::Failed {
                failure: Box::new(
                    Failure::said(Cause::Unknown, FailureCode::DriverError, said.clone()).with(own),
                ),
                said,
            },
            other @ (CliError::Simctl(_)
            | CliError::Registry(_)
            | CliError::DeviceInUse(_)
            | CliError::NotForThisKind(_)
            | CliError::NoRunnerAnswered { .. }
            | CliError::RunnerHungUp { .. }) => {
                panic!("steps are listed only beside a failure the command names: {other}")
            }
        }
    }

    /// `said` as the failure of `party`, or, when no party is named, a
    /// failure nothing at the place can judge for want of `lacking`.
    pub(crate) fn unjudged_unless(
        lacking: &'static str,
        party: Option<Cause>,
        said: impl Into<String>,
    ) -> Self {
        match party {
            Some(cause) => Self::said(cause, said),
            None => Self::unjudged(lacking, said),
        }
    }

    /// Whose failure this error is: the one judgement, wherever it is asked.
    pub(crate) fn whose(&self) -> Cause {
        match self {
            // somebody else on this machine holds it
            CliError::DeviceInUse(_) => Cause::Host,
            // the caller's own writing
            CliError::NotForThisKind(_) => Cause::Flow,
            CliError::Failed { failure, .. }
            | CliError::NoRunnerAnswered { failure, .. }
            | CliError::RunnerHungUp { failure, .. } => failure.cause(),
            CliError::Simctl(e) => simctl_cause(e),
            CliError::Registry(e) => registry_cause(e),
            CliError::Unjudged(_) => Cause::Unknown,
        }
    }

    /// Say the error and give the code the command exits with, and the
    /// failure to print.
    pub(crate) fn exit(self) -> (std::process::ExitCode, Option<Box<Failure>>) {
        let fail = crate::runner_target::fail;
        let cause = self.whose();
        match self {
            CliError::DeviceInUse(e) => {
                eprintln!("error: {e}");
                let failure = Failure::said(cause, FailureCode::DriverError, e);
                (
                    std::process::ExitCode::from(crate::device_in_use::EXIT_CODE),
                    Some(Box::new(failure)),
                )
            }
            CliError::NotForThisKind(refused) => {
                (refused.exit(), Some(Box::new(refused.failure())))
            }
            CliError::Failed { said, failure } => (fail(&said), Some(failure)),
            CliError::NoRunnerAnswered { said, failure }
            | CliError::RunnerHungUp { said, failure } => {
                (crate::runner_target::unanswered::exit(&said), Some(failure))
            }
            CliError::Simctl(e) => {
                let said = e.to_string();
                let failure = Failure::said(cause, simctl_code(&e), said.clone());
                (fail(&said), Some(Box::new(failure)))
            }
            CliError::Registry(e) => {
                let said = e.to_string();
                let failure = Failure::said(cause, FailureCode::DriverError, said.clone());
                (fail(&said), Some(Box::new(failure)))
            }
            CliError::Unjudged(said) => {
                // the message is the error's own words: a script matches on it
                let failure = Failure::said(cause, FailureCode::DriverError, said.clone());
                (fail(&said), Some(Box::new(failure)))
            }
        }
    }
}

/// Whose failure a device tool's error is, as far as the error itself says.
pub(crate) fn simctl_cause(e: &DeviceControlError) -> Cause {
    use DeviceControlError as E;
    match e {
        // the tool could not be started, did not come back, or a file of
        // the machine's could not be removed
        E::Spawn(_) | E::Timeout { .. } | E::CaptureBackpressure { .. } | E::PosterStore { .. } => {
            Cause::Host
        }
        // the recorder, a process of this machine, ended or could not be
        // read in its table, or the machine's ledger was not written
        E::RecordingNotInLedger { pid: Some(_), .. } => Cause::Host,
        // the handle of the recorder smix started names no pid
        E::RecordingNotInLedger { pid: None, .. } => Cause::Smix,
        // the caller named an app or a value this device does not have
        E::AppNotInstalled { .. } | E::NotForThisKind { .. } => Cause::Flow,
        E::DeviceLocked { .. }
        | E::DeviceStarting { .. }
        | E::NotApplied { .. }
        | E::Posture { .. } => Cause::Device,
        E::NoLauncher { .. } => Cause::App,
        // the tool answered and smix could not read the answer
        E::Malformed { .. } => Cause::Smix,
        E::LockButton { source } => setting::keyboard_cause(source),
        // the enum is open: a variant added later is not judged here
        E::NonZeroExit { .. } | _ => Cause::Unknown,
    }
}

/// The party `cause` names, and nothing for the unknown cause.
pub(crate) fn party(cause: Cause) -> Option<Cause> {
    match cause {
        Cause::Unknown => None,
        Cause::Flow | Cause::App | Cause::Device | Cause::Host | Cause::Smix | Cause::Server => {
            Some(cause)
        }
    }
}

/// The unknown cause, for a field or a failure that holds a cause where
/// nothing at the place can judge: `lacking` names the evidence that would
/// say whose it is.
pub(crate) fn unjudged_cause(lacking: &'static str) -> Cause {
    debug_assert!(!lacking.is_empty(), "what is lacking is named");
    Cause::Unknown
}

impl Failure {
    /// A failure object nothing at the place can judge, for a place that
    /// prints a code of its own or what it read: `lacking` names the
    /// evidence that would say whose it is.
    pub(crate) fn unjudged(lacking: &'static str, code: FailureCode, said: String) -> Self {
        debug_assert!(!lacking.is_empty(), "what is lacking is named");
        Failure::said(Cause::Unknown, code, said)
    }
}

fn simctl_code(e: &DeviceControlError) -> FailureCode {
    match e {
        DeviceControlError::CaptureBackpressure { .. } => FailureCode::CaptureBackpressure,
        _ => FailureCode::DriverError,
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
            CliError::DeviceInUse(s) | CliError::Unjudged(s) => {
                write!(f, "{s}")
            }
            CliError::Failed { said, .. }
            | CliError::NoRunnerAnswered { said, .. }
            | CliError::RunnerHungUp { said, .. } => write!(f, "{said}"),
            CliError::NotForThisKind(refused) => write!(f, "{}", refused.why),
        }
    }
}

impl std::error::Error for CliError {}

mod device;
mod setting;
mod steps;
pub(crate) use device::adb_whose;
pub(crate) use steps::{FailedStep, listed as steps_listed};

#[cfg(test)]
mod shipped;
#[cfg(test)]
mod unjudged;
#[cfg(test)]
mod unknown_named;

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
            CliError::no_runner_answered("nothing answered"),
            CliError::hung_up(Cause::Host, "it reset the connection"),
            CliError::unjudged("anything in the tool's words", "a sentence"),
        ]
    }

    #[test]
    fn every_error_ends_in_a_failure_and_only_a_bare_sentence_is_not_judged() {
        let mut judged = 0;
        let all = one_of_each();
        assert_eq!(all.len(), 8);
        for e in all {
            // one arm a variant, so a new variant is a compile error here
            let cause = match &e {
                CliError::Simctl(_)
                | CliError::DeviceInUse(_)
                | CliError::NoRunnerAnswered { .. }
                | CliError::RunnerHungUp { .. } => Cause::Host,
                CliError::Registry(_) | CliError::NotForThisKind(_) => Cause::Flow,
                CliError::Failed { .. } => Cause::App,
                CliError::Unjudged(_) => Cause::Unknown,
            };
            let whose = e.whose();
            let (_, failure) = e.exit();
            let failure = failure.expect("every error prints a failure");
            assert_eq!(failure.cause(), cause);
            // asked before it exits, the error gives the same answer
            assert_eq!(whose, cause);
            if cause == Cause::Unknown {
                assert_eq!(failure.message(), "a sentence");
            }
            judged += usize::from(cause != Cause::Unknown);
        }
        assert_eq!(judged, 7);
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
        let paced = DeviceControlError::CaptureBackpressure {
            retry_after: Duration::from_millis(1),
        };
        assert_eq!(simctl_cause(&paced), Cause::Host);
        assert_eq!(simctl_code(&paced), FailureCode::CaptureBackpressure);
        // the recorder's handle named no pid: smix's own; it named one that
        // ended or that the process table did not answer for: the machine's
        let not_in_ledger = |pid| DeviceControlError::RecordingNotInLedger {
            why: "it ended".into(),
            pid,
            stopped: Ok(()),
        };
        assert_eq!(simctl_cause(&not_in_ledger(None)), Cause::Smix);
        assert_eq!(simctl_cause(&not_in_ledger(Some(7))), Cause::Host);
        let exited = DeviceControlError::non_zero_exit("simctl terminate", 3, "refused");
        assert_eq!(simctl_cause(&exited), Cause::Unknown);
        assert_eq!(simctl_code(&exited), FailureCode::DriverError);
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

    /// A read the runner took and never answered is the machine's and says
    /// what to look at; an error the runner answered with says only itself.
    #[test]
    fn a_read_never_answered_is_the_machine_s_and_says_what_to_look_at() {
        use smix_driver::RunnerTransportError as E;
        let of = |e: E| {
            let said = e.to_string();
            let CliError::Failed { said, failure } = CliError::runner(&e, said) else {
                panic!("a plain failure, not exit 6: {e:?}");
            };
            (said, failure.cause())
        };
        assert_eq!(
            of(E::NoAnswerWithin {
                endpoint: "/coordinate-space".into(),
                tries: 2,
                each: std::time::Duration::from_millis(20_500),
            }),
            (
                "the runner took the /coordinate-space request and did not answer within 41 s \
                 (2 tries of 20.5 s); the runner may be waiting on the app under test, for \
                 example on a main thread kept busy; look at the screen (`smix sim screenshot \
                 --device <device> <out.png>`) and at the app's own log before reading again"
                    .to_owned(),
                Cause::Host
            )
        );
        let refused = E::NonSuccessStatus {
            endpoint: "/coordinate-space".into(),
            status: 500,
            body: "refused".into(),
        };
        let itself = refused.to_string();
        assert_eq!(of(refused), (itself, Cause::Smix));
    }

    /// The command a read never answered names as the next thing to look
    /// at is one smix takes as written, its placeholders filled in.
    #[test]
    fn the_command_to_look_at_next_parses() {
        use clap::Parser as _;
        let next = smix_runner_client::NO_ANSWER_NEXT;
        let quoted: Vec<&str> = next.split('`').skip(1).step_by(2).collect();
        assert_eq!(quoted.len(), 1, "{next}");
        let line = quoted[0]
            .replace("<device>", "made-up")
            .replace("<out.png>", "out.png");
        let words: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(words[0], "smix", "{line}");
        let parsed = crate::args::Cli::try_parse_from(&words);
        assert!(
            parsed.is_ok(),
            "`{line}`: {}",
            parsed.err().map(|e| e.to_string()).unwrap_or_default()
        );
    }
}
