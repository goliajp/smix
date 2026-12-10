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
        // a ledger of this machine, or its simctl, did not answer; a port
        // that reaches another device is held by somebody else here
        TargetError::PortUnreadable { .. }
        | TargetError::SimctlUnanswered { .. }
        | TargetError::PortOwner { .. } => Cause::Host,
        TargetError::Emulator { address, .. } => emulator_cause(&address),
    };
    CliError::said(cause, said)
}

/// A device nothing classifies is a name the caller typed; so is a line
/// with no device for a port two platforms' devices are registered on.
fn no_platform_cause(e: &NoPlatform) -> Cause {
    match e {
        NoPlatform::Device(_) | NoPlatform::MixedPort(_) => Cause::Flow,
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
        E::Refused { .. } => CliError::unjudged(
            "what usbmuxd's result number means for a request to list devices",
            said,
        ),
    }
}

/// What the pieces of an adb teardown say together: with none that adb
/// itself ended in failure, every failure is this machine not running adb.
fn adb_said_no<'a>(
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
        // the adb of this machine does not start
        E::Adb(_) | E::NotRemoved(NotRemoved::NotRun { .. }) => CliError::host(said),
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
