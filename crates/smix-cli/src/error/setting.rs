//! Whose failure an error of `adb`'s or of a runner call's is, for the
//! commands that set and read a device's state and say the error in its
//! own words.

use super::CliError;
use smix_adb::AdbError;
use smix_error::Cause;

/// Whose failure an error of a simulator's keyboard, or of its lock button,
/// is; `Unknown` where CoreSimulator or SimulatorKit said no in words smix
/// cannot tell apart.
pub(crate) fn keyboard_cause(e: &smix_simctl::keyboard::KeyboardError) -> Cause {
    use smix_simctl::keyboard::KeyboardError as E;
    match e {
        E::Toolchain(_) => Cause::Host,
        E::NotBooted { .. } | E::NotListed { .. } => Cause::Device,
        // a function of SimulatorKit's, called in this process, gave
        // nothing back where it is written to give a message
        E::NoKeyMessage { .. } | E::NoLockMessage => Cause::Smix,
        // CoreSimulator or SimulatorKit said no, in an NSError's words or
        // none, with no code smix knows
        E::NotSet { .. } | E::NoClient { .. } => Cause::Unknown,
    }
}

impl CliError {
    /// `said` for a failure of `adb`'s, judged by what `e` is.
    pub(crate) fn adb_said(e: &AdbError, said: impl Into<String>) -> Self {
        match super::adb_whose(e) {
            Some(cause) => CliError::said(cause, said),
            None => CliError::unjudged(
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
        let said = e.to_string();
        Self::keyboard_said(&e, said)
    }

    /// The error of `sim lock` in the words it says, judged as the
    /// keyboard's error a lock button that was not pressed carries.
    pub(crate) fn lock(e: smix_simctl::DeviceControlError) -> Self {
        let said = e.to_string();
        match e {
            smix_simctl::DeviceControlError::LockButton { source } => {
                Self::keyboard_said(&source, said)
            }
            other => CliError::Simctl(other),
        }
    }

    /// `said` for a failure of a simulator's keyboard, judged by what `e` is.
    fn keyboard_said(e: &smix_simctl::keyboard::KeyboardError, said: String) -> Self {
        match keyboard_cause(e) {
            Cause::Unknown => CliError::unjudged(
                "a reason CoreSimulator or SimulatorKit gives in a form that can be told apart",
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

    /// One keyboard error of each kind, and whose failure it is.
    fn keyboard_errors() -> [(smix_simctl::keyboard::KeyboardError, Cause); 7] {
        use smix_simctl::keyboard::KeyboardError as E;
        [
            (
                E::Toolchain("SimulatorKit could not be loaded from /x".into()),
                Cause::Host,
            ),
            (E::NotBooted { udid: "U-1".into() }, Cause::Device),
            (E::NotListed { udid: "U-1".into() }, Cause::Device),
            (
                E::NotSet {
                    udid: "U-1".into(),
                    on: true,
                    said: Some("The device refused.".into()),
                },
                Cause::Unknown,
            ),
            (
                E::NoClient {
                    udid: "U-1".into(),
                    said: None,
                },
                Cause::Unknown,
            ),
            // a function of this process gave nothing back: smix's own
            (E::NoKeyMessage { usage: 0x2b }, Cause::Smix),
            (E::NoLockMessage, Cause::Smix),
        ]
    }

    #[test]
    fn a_keyboard_error_says_whose_failure_it_is_and_keeps_its_words() {
        let mut judged = 0;
        for (e, cause) in keyboard_errors() {
            let words = e.to_string();
            let error = CliError::keys(e);
            assert_eq!(error.whose(), cause, "{words}");
            assert_eq!(error.to_string(), words);
            judged += 1;
        }
        assert_eq!(judged, 7);
    }

    /// A lock button that was not pressed is judged as the keyboard's error
    /// it carries, in the sentence `sim lock` printed for it before.
    #[test]
    fn a_lock_button_not_pressed_says_whose_failure_it_is() {
        use smix_simctl::DeviceControlError;
        let mut judged = 0;
        for (source, cause) in keyboard_errors() {
            let before = DeviceControlError::non_zero_exit("lock", 1, source.to_string());
            let error = CliError::lock(DeviceControlError::LockButton { source });
            assert_eq!(error.whose(), cause, "{before}");
            assert_eq!(error.to_string(), before.to_string());
            // a reason smix cannot tell apart names the evidence it lacks
            let named = !matches!(error, CliError::Unjudged(_));
            assert_eq!(named, cause != Cause::Unknown, "{before}");
            judged += 1;
        }
        assert_eq!(judged, 7);
    }

    /// The sentences of the keyboard's errors are the ones they were
    /// before the reasons were told apart.
    #[test]
    fn a_keyboard_error_says_the_words_it_said_before() {
        use smix_simctl::keyboard::KeyboardError as E;
        let set = |on, said: Option<&str>| E::NotSet {
            udid: "U-1".into(),
            on,
            said: said.map(Into::into),
        };
        let all = [
            (
                set(true, None),
                "CoreSimulator did not connect the hardware keyboard of U-1: it gave no reason",
            ),
            (
                set(false, Some("")),
                "CoreSimulator did not disconnect the hardware keyboard of U-1: it gave no reason",
            ),
            (
                set(true, Some("busy")),
                "CoreSimulator did not connect the hardware keyboard of U-1: busy",
            ),
            (
                E::NoClient {
                    udid: "U-1".into(),
                    said: Some("busy".into()),
                },
                "SimulatorKit gave no keyboard for U-1",
            ),
            (
                E::NoKeyMessage { usage: 0x2b },
                "SimulatorKit made no message for key 0x2b",
            ),
            (
                E::NoLockMessage,
                "SimulatorKit made no message for the lock button",
            ),
        ];
        let mut read = 0;
        for (e, words) in all {
            assert_eq!(e.to_string(), words);
            read += 1;
        }
        assert_eq!(read, 6);
    }
}
