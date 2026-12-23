//! Whose failure it is when a runner command stops on another crate's
//! typed error: read from the variant, never from the sentence.

use crate::CliError;
use smix_error::Cause;
use smix_simctl::registry::EmulatorAddress;
use smix_target::{NoPlatform, TargetError};

/// A runner whose port or platform could not be told.
pub(crate) fn not_dialled(e: TargetError) -> CliError {
    let said = e.to_string();
    let cause = match e {
        TargetError::Registry(registry) => return CliError::Registry(registry),
        // the caller named a device nobody registered, or a port that is none
        TargetError::Unknown { .. }
        | TargetError::NotAddressable(_)
        | TargetError::MissingPort { .. }
        | TargetError::BadEnvPort(_) => Cause::Flow,
        TargetError::NoPlatform(none) => no_platform_cause(&none),
        // a ledger of this machine, or its simctl or adb, did not answer; a port
        // that reaches another device is held by somebody else here
        TargetError::PortUnreadable { .. }
        | TargetError::SimctlUnanswered { .. }
        | TargetError::AdbUnanswered { .. }
        | TargetError::PortOwner { .. } => Cause::Host,
        TargetError::Emulator { address, .. } => emulator_cause(&address),
    };
    CliError::said(cause, said)
}

/// A device nothing classifies is a name the caller typed; so is a line
/// with no device for a port two platforms' devices are registered on.
pub(crate) fn no_platform_cause(e: &NoPlatform) -> Cause {
    match e {
        NoPlatform::Device(_) | NoPlatform::MixedPort(_) => Cause::Flow,
        // this machine's adb or simctl did not say whether it lists the device
        NoPlatform::AdbUnanswered { .. } | NoPlatform::SimctlUnanswered { .. } => Cause::Host,
    }
}

pub(crate) fn no_platform(e: NoPlatform) -> CliError {
    CliError::said(no_platform_cause(&e), e.to_string())
}

fn emulator_cause(address: &EmulatorAddress) -> Cause {
    match address {
        // registered, and not running or not answering adb now
        EmulatorAddress::NotRunning { .. } | EmulatorAddress::NotAnswering { .. } => Cause::Device,
        // the registry's row records a slot and no AVD
        EmulatorAddress::NoIdentityRecorded { .. } => Cause::Host,
        // an emulator that is addressed is no refusal
        EmulatorAddress::At { .. } | EmulatorAddress::MovedTo { .. } => Cause::Smix,
    }
}

/// usbmuxd could not list the devices on the bus.
pub(crate) fn usbmux(e: smix_usbmux::UsbmuxError) -> CliError {
    use smix_usbmux::UsbmuxError as E;
    let said = e.to_string();
    match e {
        // no daemon on this machine, or its socket failed
        E::NoDaemon | E::Io(_) => CliError::host(said),
        // the daemon answered and smix could not read the answer
        E::Wire(_) | E::MissingField { .. } => CliError::said(Cause::Smix, said),
        // the numbers smix-usbmux names: 2, the device is not connected; 3,
        // nothing is listening on the port of the device asked for
        E::Refused { number: 2 | 3, .. } => CliError::said(Cause::Device, said),
        // any other number smix-usbmux does not name
        E::Refused { .. } => CliError::unjudged(
            "what usbmuxd's result number means for a request to list devices",
            said,
        ),
    }
}

/// What the pieces of an adb teardown say together: with none that adb
/// itself ended in failure, every failure is this machine not running adb,
/// or its adb not coming back.
pub(crate) fn adb_said_no<'a>(
    parts: impl IntoIterator<Item = &'a smix_adb::NoAnswer>,
    said: String,
) -> CliError {
    if parts.into_iter().any(smix_adb::NoAnswer::ran) {
        CliError::unjudged(
            "a typed reason from adb or the device for the command it ended in failure",
            said,
        )
    } else {
        CliError::host(said)
    }
}

/// The runner's package is still on the Android device.
pub(crate) fn not_uninstalled(e: smix_capsule::runner_android::UninstallError) -> CliError {
    use smix_adb::packages::NotRemoved;
    use smix_capsule::runner_android::UninstallError as E;
    let said = e.to_string();
    match &e {
        // the adb of this machine does not start, or did not come back
        E::Adb(_) | E::NotRemoved(NotRemoved::NotRun { .. } | NotRemoved::TimedOut { .. }) => {
            CliError::host(said)
        }
        E::NotStopped(part) | E::PackagesUnread(part) | E::ForwardsUnread { why: part, .. } => {
            adb_said_no([part], said)
        }
        E::ForwardsLeft { left, .. } => adb_said_no(left.iter().map(|(_, part)| part), said),
        E::NotRemoved(NotRemoved::Refused { .. }) => CliError::unjudged(
            "a reason from the device's package manager that tells a policy's refusal from a fault",
            said,
        ),
    }
}

/// The Android runner was not stopped.
pub(crate) fn android_not_down(e: smix_capsule::runner_android::AndroidDownError) -> CliError {
    use smix_capsule::runner_android::AndroidDownError as E;
    let said = e.to_string();
    match &e {
        // adb does not start; no place for ledgers, another run holds the
        // device, or whose it is did not read
        E::Adb(_) | E::Refused(_) => CliError::host(said),
        E::Unfinished {
            not_stopped,
            forwards,
            ..
        } => {
            let left = forwards.failed.iter().map(|(_, part)| part);
            adb_said_no(not_stopped.iter().chain(&forwards.unread).chain(left), said)
        }
    }
}

/// The runner's sources could not be put in place: `said` is the sentence.
pub(crate) fn sources(e: &smix_runner_sources::ExtractError, said: String) -> CliError {
    use smix_runner_sources::ExtractError as E;
    match e {
        // a directory of this machine could not be read, made or written
        E::Io { .. } => CliError::host(said),
        // the caller's directory holds something and --force was not given
        E::DestinationNotEmpty(_) => CliError::said(Cause::Flow, said),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_adb::NoAnswer;
    use smix_adb::packages::NotRemoved;
    use smix_capsule::runner_android::{AndroidDownError, ForwardReceipt, UninstallError};
    use std::os::unix::process::ExitStatusExt;

    fn not_run() -> NoAnswer {
        NoAnswer::not_run("adb -s e forward --list", &std::io::Error::other("no adb"))
    }

    fn exited() -> NoAnswer {
        let out = std::process::Output {
            status: std::process::ExitStatus::from_raw(256),
            stdout: Vec::new(),
            stderr: b"device offline".to_vec(),
        };
        NoAnswer::exited("adb -s e forward --list", &out)
    }

    fn uninstall_rows() -> Vec<(UninstallError, Cause)> {
        let serial = || "e".to_string();
        let unread = |why| UninstallError::ForwardsUnread {
            serial: serial(),
            why,
        };
        let left = |left| UninstallError::ForwardsLeft {
            serial: serial(),
            left,
        };
        vec![
            (UninstallError::Adb("does not start".into()), Cause::Host),
            (UninstallError::NotStopped(not_run()), Cause::Host),
            (UninstallError::NotStopped(exited()), Cause::Unknown),
            (UninstallError::PackagesUnread(not_run()), Cause::Host),
            (UninstallError::PackagesUnread(exited()), Cause::Unknown),
            (unread(not_run()), Cause::Host),
            (unread(exited()), Cause::Unknown),
            (left(vec![(1, not_run()), (2, not_run())]), Cause::Host),
            (left(vec![(1, not_run()), (2, exited())]), Cause::Unknown),
            (
                UninstallError::NotRemoved(NotRemoved::NotRun {
                    package: "a.b".into(),
                    kind: std::io::ErrorKind::NotFound,
                    error: "no adb".into(),
                }),
                Cause::Host,
            ),
            (
                UninstallError::NotRemoved(NotRemoved::TimedOut {
                    package: "a.b".into(),
                    serial: serial(),
                    after: std::time::Duration::from_secs(300),
                }),
                Cause::Host,
            ),
            (
                UninstallError::NotRemoved(NotRemoved::Refused {
                    package: "a.b".into(),
                    serial: serial(),
                    said: "Failure".into(),
                }),
                Cause::Unknown,
            ),
        ]
    }

    #[test]
    fn an_adb_that_was_not_run_is_the_host_and_one_that_said_no_is_not_judged() {
        let mut read = 0;
        for (error, cause) in uninstall_rows() {
            let said = error.to_string();
            let judged = not_uninstalled(error);
            assert_eq!(judged.whose(), cause, "{said}");
            assert_eq!(judged.to_string(), said);
            read += 1;
        }
        assert_eq!(read, 12);
    }

    #[test]
    fn a_down_on_android_that_did_not_finish_is_read_part_by_part() {
        let unfinished = |not_stopped: Option<NoAnswer>, forwards: ForwardReceipt| {
            android_not_down(AndroidDownError::Unfinished {
                said: "said".into(),
                not_stopped,
                forwards,
            })
            .whose()
        };
        let none = ForwardReceipt::default;
        let unread = |why| ForwardReceipt {
            unread: Some(why),
            ..ForwardReceipt::default()
        };
        let left = |why| ForwardReceipt {
            failed: vec![(22094, why)],
            ..ForwardReceipt::default()
        };
        assert_eq!(unfinished(Some(not_run()), none()), Cause::Host);
        assert_eq!(unfinished(Some(exited()), none()), Cause::Unknown);
        assert_eq!(unfinished(None, unread(not_run())), Cause::Host);
        assert_eq!(unfinished(None, unread(exited())), Cause::Unknown);
        assert_eq!(unfinished(None, left(not_run())), Cause::Host);
        assert_eq!(unfinished(None, left(exited())), Cause::Unknown);
        assert_eq!(unfinished(Some(not_run()), left(exited())), Cause::Unknown);
        let refused = android_not_down(AndroidDownError::Refused("held".into()));
        assert_eq!(refused.whose(), Cause::Host);
    }

    #[test]
    fn a_usbmux_error_says_whose_failure_it_is() {
        use smix_usbmux::UsbmuxError as E;
        let rows = [
            (E::NoDaemon, Cause::Host),
            (E::Io(std::io::Error::other("closed")), Cause::Host),
            (
                E::MissingField {
                    field: "DeviceList".into(),
                },
                Cause::Smix,
            ),
            // the two numbers smix-usbmux names: the device is not on the
            // bus, or it has nothing on the port
            (
                E::Refused {
                    number: 2,
                    detail: "device 7 is not connected".into(),
                },
                Cause::Device,
            ),
            (
                E::Refused {
                    number: 3,
                    detail: "nothing is listening on port 22087 of device 7".into(),
                },
                Cause::Device,
            ),
            (
                E::Refused {
                    number: 99,
                    detail: "connecting to port 22087 of device 7 failed".into(),
                },
                Cause::Unknown,
            ),
        ];
        let mut read = 0;
        for (error, cause) in rows {
            let said = error.to_string();
            let judged = usbmux(error);
            assert_eq!(judged.whose(), cause, "{said}");
            assert_eq!(judged.to_string(), said);
            read += 1;
        }
        assert_eq!(read, 6);
    }

    #[test]
    fn a_target_that_cannot_be_dialled_says_whose_failure_it_is() {
        let rows = [
            (
                TargetError::MissingPort {
                    endpoint: "http://127.0.0.1".into(),
                },
                Cause::Flow,
            ),
            (
                TargetError::BadEnvPort(smix_target::BadEnvPort("soon".into())),
                Cause::Flow,
            ),
            (
                TargetError::SimctlUnanswered {
                    device: "made-up".into(),
                    why: "timed out".into(),
                },
                Cause::Host,
            ),
            (
                TargetError::NoPlatform(NoPlatform::MixedPort(22087)),
                Cause::Flow,
            ),
            (
                TargetError::AdbUnanswered {
                    alias: "pixel".into(),
                    why: "adb devices exited 1".into(),
                },
                Cause::Host,
            ),
            (
                TargetError::NoPlatform(NoPlatform::SimctlUnanswered {
                    device: "00000000-0000-4000-8000-0000000005A1".into(),
                    why: "simctl list devices exited 1".into(),
                }),
                Cause::Host,
            ),
            (
                TargetError::NoPlatform(NoPlatform::AdbUnanswered {
                    device: "emulator-5996".into(),
                    why: "adb devices did not answer in 30 s".into(),
                }),
                Cause::Host,
            ),
            (
                TargetError::Registry(smix_simctl::registry::RegistryError::UnknownDevice {
                    device_ref: "made-up".into(),
                    known: Vec::new(),
                }),
                Cause::Flow,
            ),
        ];
        let mut read = 0;
        for (error, cause) in rows {
            let said = error.to_string();
            let judged = not_dialled(error);
            assert_eq!(judged.whose(), cause, "{said}");
            assert_eq!(judged.to_string(), said);
            read += 1;
        }
        assert_eq!(read, 8);
        let no_avd = EmulatorAddress::NoIdentityRecorded {
            serial: "emulator-5996".into(),
        };
        assert_eq!(emulator_cause(&no_avd), Cause::Host);
    }

    #[test]
    fn a_directory_that_holds_something_is_the_caller_s() {
        let full = smix_runner_sources::ExtractError::DestinationNotEmpty("made-up".into());
        let said = format!("runner install: {full}");
        assert_eq!(sources(&full, said).whose(), Cause::Flow);
    }
}
