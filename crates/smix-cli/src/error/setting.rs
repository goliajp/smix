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

    /// A failure of a simulator's keyboard in its own words, judged by
    /// what `e` is.
    pub(crate) fn keys(e: smix_simctl::keyboard::KeyboardError) -> Self {
        use smix_simctl::keyboard::KeyboardError as E;
        let said = e.to_string();
        match e {
            E::Toolchain(_) => CliError::host(said),
            E::NotBooted { .. } | E::NotListed { .. } => CliError::said(Cause::Device, said),
            E::Refused(_) => CliError::unjudged(
                "a reason CoreSimulator or SimulatorKit gives in a form that can be told apart",
                said,
            ),
        }
    }

    /// `said` for a record of a device smix made that was not written,
    /// read or removed, judged by what `e` is.
    pub(crate) fn record_said(
        e: &smix_lease::owners::created::RecordError,
        said: impl Into<String>,
    ) -> Self {
        use smix_lease::owners::created::RecordError as E;
        match e {
            // the id the caller gave cannot be a record's name
            E::NotAName { .. } => CliError::said(Cause::Flow, said),
            // a file of this machine's, unreadable or not what smix wrote
            E::Io { .. } | E::Malformed { .. } => CliError::host(said),
            // smix's own record did not serialize
            E::Unwritable(_) => CliError::said(Cause::Smix, said),
        }
    }

    /// `said` for a failure that quotes `inner`: whose it is, is whose
    /// `inner` is.
    pub(crate) fn said_of(inner: &CliError, said: impl Into<String>) -> Self {
        match inner.whose() {
            Cause::Unknown => CliError::unjudged(
                "a typed reason in the tool's error this sentence quotes",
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

    #[test]
    fn a_keyboard_error_says_whose_failure_it_is_and_keeps_its_words() {
        use smix_simctl::keyboard::KeyboardError as E;
        let all = [
            (
                E::Toolchain("SimulatorKit could not be loaded from /x".into()),
                Cause::Host,
            ),
            (E::NotBooted { udid: "U-1".into() }, Cause::Device),
            (E::NotListed { udid: "U-1".into() }, Cause::Device),
            (
                E::Refused("SimulatorKit gave no keyboard for U-1".into()),
                Cause::Unknown,
            ),
        ];
        let mut judged = 0;
        for (e, cause) in all {
            let words = e.to_string();
            let error = CliError::keys(e);
            assert_eq!(error.whose(), cause, "{words}");
            assert_eq!(error.to_string(), words);
            judged += 1;
        }
        assert_eq!(judged, 4);
    }
}
