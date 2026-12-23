use super::*;

/// What each CLI command that is not a [`DeviceControl`] method does on
/// each kind of device, in [`DeviceKind::ALL`] order, like
/// [`ACTION_PLATFORMS`].
///
/// `log` is not a trait method because it is a stream printed as it
/// arrives, and the trait has no method of that shape. Its Android cells
/// read logcat over adb, which addresses an emulator and a registered
/// phone alike. Its Apple cells are refusals: smix reads an iOS log only
/// through `simctl spawn <udid> log stream`, and the phone's refusal names
/// what devicectl has, which `a-refusal-devicectl-outgrew` checks against
/// the installed devicectl.
pub const COMMAND_PLATFORMS: &[(&str, [Availability; 4])] = {
    use Availability::{RefusedByName as No, Works as Yes};
    &[(
        "log",
        [
            No {
                why: "`sim log` reads Android's logcat, and a simulator's log is the unified log, which this command is not wired to",
                instead: "read it with `xcrun simctl spawn <udid> log stream --predicate 'subsystem == \"<bundle id>\"'`",
            },
            Yes,
            No {
                why: "smix reads an iOS log only through `simctl spawn <udid> log stream`, a CoreSimulator facility, and devicectl has no verb that reads a device's log: `device process launch --console` relays only the output of an app it launches, and `device sysdiagnose` gathers an archive",
                instead: "read the device's log in Console.app on this Mac, with the device chosen in its sidebar",
            },
            Yes,
        ],
    )]
};

/// What one such command does on one kind of device, or `None` if the
/// table has no row for it.
#[must_use]
pub fn command_availability(command: &str, kind: DeviceKind) -> Option<Availability> {
    let idx = DeviceKind::ALL.iter().position(|k| *k == kind)?;
    COMMAND_PLATFORMS
        .iter()
        .find(|(name, _)| *name == command)
        .map(|(_, row)| row[idx])
}

#[cfg(test)]
mod tests;
