//! What a runner's command does on the kind of device it was given, from the
//! table every such refusal is read from.

use crate::CliError;
use crate::not_for_this_kind::Typed;
use crate::platform::RunPlatform;
use smix_error::Cause;
use smix_sdk::device_control::runner_availability;
use smix_simctl::registry::DeviceKind;

/// Refuse `command`, a row of the table, on `device`, when that is of a kind
/// the command does nothing on.
pub(crate) fn supported(command: &str, kind: DeviceKind, device: &str) -> Result<(), CliError> {
    let cell = runner_availability(command, kind).expect("each runner command has a row");
    cell.refusal(device)
        .map_or(Ok(()), |why| Err(CliError::said(Cause::Flow, why)))
}

/// The id of `device`, on which `command` is known to do something. A kind
/// that is known is asked first: a device that is off or gone would
/// otherwise be named as what stands in the way.
pub(crate) fn resolved(command: &str, device: &str) -> Result<String, CliError> {
    if let Some(kind) = known(device) {
        supported(command, kind, device)?;
    }
    let id = crate::resolve_device(device)?;
    supported(command, kind_on(RunPlatform::Ios, device), device)?;
    Ok(id)
}

/// The kind of `device`: as it is registered or as its form says, else one
/// of `platform`, which was read from what is attached or typed.
pub(crate) fn kind_on(platform: RunPlatform, device: &str) -> DeviceKind {
    known(device).unwrap_or(match platform {
        RunPlatform::Ios => DeviceKind::Simulator,
        RunPlatform::Android => DeviceKind::Emulator,
    })
}

/// The kind `device` is registered as, else the one its form gives away.
pub(super) fn known(device: &str) -> Option<DeviceKind> {
    crate::running_devices::kind_known(&crate::load_registry().registry, device)
}

/// `given` unless it is what `SMIX_RUNNER_PROJECT` says: a variable set for
/// the iOS runner is no flag typed for this one.
pub(super) fn typed_project(given: Option<&std::path::Path>) -> Option<&std::path::Path> {
    given.filter(|path| {
        std::env::var_os("SMIX_RUNNER_PROJECT").is_none_or(|set| set != path.as_os_str())
    })
}

/// `--runner-project` names an Xcode project, and an Android runner is built
/// from none.
pub(crate) fn no_runner_project(
    command: &str,
    given: Option<&std::path::Path>,
) -> Result<(), CliError> {
    typed_project(given).map_or(Ok(()), |_| {
        Err(CliError::not_for_this_kind(
            Typed::RunnerProjectOfAndroid,
            format!(
                "{command} on an Android device does not take --runner-project: the Android \
                 runner is built from no Xcode project. Leave it out."
            ),
        ))
    })
}

/// `--platform` beside a device says nothing the device does not: one that
/// says otherwise is a mistake in one of the two.
pub(crate) fn platform_agrees(
    given: Option<RunPlatform>,
    device: Option<&str>,
) -> Result<(), CliError> {
    let Some((given, device)) = given.zip(device) else {
        return Ok(());
    };
    let (of, what) = match known(device) {
        None => return Ok(()),
        Some(DeviceKind::Simulator) => (RunPlatform::Ios, "an iOS Simulator"),
        Some(DeviceKind::PhysicalIos) => (RunPlatform::Ios, "a physical iPhone or iPad"),
        Some(DeviceKind::Emulator) => (RunPlatform::Android, "an Android emulator"),
        Some(DeviceKind::PhysicalAndroid) => (RunPlatform::Android, "a physical Android device"),
    };
    if given == of {
        return Ok(());
    }
    let given = match given {
        RunPlatform::Ios => "ios",
        RunPlatform::Android => "android",
    };
    Err(CliError::not_for_this_kind(
        Typed::RunnerPlatformOfAnotherKind,
        format!(
            "--platform {given} was given, and {device} is {what}. Leave --platform out: the \
             device says which runner it has."
        ),
    ))
}
