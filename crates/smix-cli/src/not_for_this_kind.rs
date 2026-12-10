//! A value typed on the command line that cannot apply to this kind of
//! device: the command line is at fault, nothing has been sent, and the
//! command exits as a usage error. A refusal decided from what the device
//! or a record says is not one of these.

use smix_error::Cause;

/// What a usage error exits with.
const USAGE: u8 = 2;

/// Each typed value smix refuses for the kind of device it was typed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Typed {
    /// `sim permission`: a permission the other platform has.
    PermissionOfAnotherPlatform,
    /// `sim permission`: one `simctl privacy` has no service for.
    PermissionASimulatorCannotBeTold,
    /// `sim boot --cold` or `--window` for a device smix boots no such way.
    BootFlag,
    /// `sim boot --unlock-pin` for a device with no Android lock screen.
    BootUnlockPin,
    /// `sim launch --child-env` for a device no simulator's launchd starts.
    LaunchChildEnv,
    /// `sim terminate --reclaim` for a phone.
    TerminateReclaim,
    /// `sim locale --reboot` for an emulator.
    LocaleReboot,
    /// A setting the device's platform does not have.
    SettingOfAnotherPlatform,
    /// A setting's value only the other platform takes.
    SettingValueOfAnotherPlatform,
    /// `runner up --runner-project` or `--supervise` for an Android device.
    RunnerUpIosFlag,
    /// `runner up --team` or `--runner-bundle-prefix` for a device whose
    /// runner is not signed.
    RunnerUpSigning,
    /// `sim register --runner-bundle-prefix` or `--avd` with a `--kind`
    /// that carries neither.
    RegisterValue,
}

/// One such refusal: which, and the sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotForThisKind {
    pub(crate) typed: Typed,
    pub(crate) why: String,
}

impl NotForThisKind {
    /// Say it and give the usage code. With `--json` the object carries
    /// the sentence; the cause is the caller's own writing, which the
    /// causes name `flow`.
    pub(crate) fn exit(&self) -> std::process::ExitCode {
        eprintln!("error: {}", self.why);
        if let Some(verb) = crate::outcome::running().filter(|_| crate::outcome::json()) {
            crate::outcome::print_read(
                false,
                &crate::outcome::fields!({
                    "verb": verb,
                    "cause": Cause::Flow,
                    "message": self.why,
                }),
            );
        }
        std::process::ExitCode::from(USAGE)
    }
}
