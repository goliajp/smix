//! Whose failure an error of `adb`'s or of a runner call's is, for the
//! commands that set and read a device's state and say the error in its
//! own words.

use super::CliError;
use smix_adb::AdbError;
use smix_error::Cause;

impl CliError {
    /// `said` for a failure of `adb`'s, judged by what `e` is.
    pub(crate) fn adb_said(e: &AdbError, said: impl Into<String>) -> Self {
        use AdbError as E;
        match e {
            // the tool was not found, did not start or did not come back
            E::Spawn(_) | E::BinaryNotFound | E::NoSdk | E::CannotStart(_) | E::TimedOut { .. } => {
                CliError::host(said)
            }
            // the emulator was told to quit and has not
            E::StillListed { .. } => CliError::said(Cause::Device, said),
            // adb answered and smix could not read the answer
            E::Malformed { .. } => CliError::said(Cause::Smix, said),
            // the enum is open: a variant added later is not judged here
            E::NonZeroExit { .. } | _ => CliError::unjudged(
                "a typed reason from adb for the command that exited non-zero",
                said,
            ),
        }
    }

    /// A runner call that did not come back with an answer, in its own
    /// words: whose it is comes from the one judgement of such an error.
    pub(crate) fn runner(e: &smix_driver::RunnerTransportError) -> Self {
        Self::said(smix_driver::transport_cause(e), e.to_string())
    }

    /// `said` for a failure of a device tool's, judged by what `e` is.
    pub(crate) fn tool_said(e: &smix_simctl::DeviceControlError, said: impl Into<String>) -> Self {
        match super::simctl_cause(e) {
            Cause::Unknown => CliError::unjudged(
                "a typed reason from the device tool for the command that exited non-zero",
                said,
            ),
            cause @ (Cause::Flow
            | Cause::App
            | Cause::Device
            | Cause::Host
            | Cause::Smix
            | Cause::Server) => CliError::said(cause, said),
        }
    }

    /// A failure of `adb`'s in its own words.
    pub(crate) fn adb(e: AdbError) -> Self {
        let said = e.to_string();
        Self::adb_said(&e, said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn an_adb_error_says_whose_failure_it_is_and_keeps_its_words() {
        let all = [
            (
                AdbError::Spawn(std::io::Error::other("no such tool")),
                Cause::Host,
            ),
            (AdbError::BinaryNotFound, Cause::Host),
            (AdbError::NoSdk, Cause::Host),
            (
                AdbError::CannotStart("it does not start".into()),
                Cause::Host,
            ),
            (
                AdbError::TimedOut {
                    subcommand: "shell".into(),
                    serial: None,
                    after: Duration::from_secs(1),
                },
                Cause::Host,
            ),
            (
                AdbError::StillListed {
                    serial: "emulator-5998".into(),
                    waited: Duration::from_secs(1),
                },
                Cause::Device,
            ),
            (
                AdbError::Malformed {
                    subcommand: "shell".into(),
                    detail: "no line".into(),
                },
                Cause::Smix,
            ),
            (
                AdbError::NonZeroExit {
                    subcommand: "shell".into(),
                    serial: None,
                    code: 1,
                    stderr: "refused".into(),
                },
                Cause::Unknown,
            ),
        ];
        let mut judged = 0;
        for (e, cause) in all {
            let words = e.to_string();
            let error = CliError::adb(e);
            assert_eq!(error.whose(), cause, "{words}");
            assert_eq!(error.to_string(), words);
            judged += 1;
        }
        assert_eq!(judged, 8);
    }
}
