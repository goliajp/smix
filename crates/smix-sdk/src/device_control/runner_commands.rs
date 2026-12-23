use super::*;

/// What each command that brings a runner up, keeps it or takes it away does
/// on each kind of device, in [`DeviceKind::ALL`] order, like
/// [`COMMAND_PLATFORMS`]. A row is the command's name with `_` for the space.
///
/// A command given a port alone acts on the iOS runner recorded there and
/// asks no row: which device it is comes from the record.
pub const RUNNER_PLATFORMS: &[(&str, [Availability; 4])] = {
    use Availability::{RefusedByName as No, Works as Yes};
    use RefusalRule as Rule;

    const NOT_RESTARTED_IN_PLACE: Availability = No {
        rule: Rule::NotWiredYet,
        why: "cycling restarts the xcodebuild test host, and the Android runner is an instrumentation smix is not wired to restart in place",
        instead: "`smix runner down --device <serial>`, then `smix runner up --device <serial> --platform android`",
    };
    const NOT_TAKEN_OFF: Availability = No {
        rule: Rule::NotWiredYet,
        why: "the iOS runner is installed by xcodebuild when it is brought up, and smix is not wired to take it off",
        instead: "`smix runner down --device <device>` stops it, and `smix sim uninstall --device <device> --app <ID>` removes it, once for each of its two apps: `dev.smix.SmixRunner` and `dev.smix.SmixRunnerUITests.xctrunner`, or the same under the prefix it was built with",
    };
    const FORWARDED_BY_ADB: Availability = No {
        rule: Rule::AnotherCommandDoesIt,
        why: "`smix runner up` forwards the port over adb itself",
        instead: "bring the runner up; the forward stays for as long as it does",
    };
    const NO_CAPSULE_THERE: Availability = No {
        rule: Rule::AnotherCommandDoesIt,
        why: "a capsule is brought up on a simulator alone, so there is none on this device to take down",
        instead: "`smix runner down --device <device>`",
    };
    const BOOTED_BY_ITS_OWNER: &str =
        "a capsule begins by booting the device, and a phone's power is its owner's";

    &[
        ("runner_up", [Yes, Yes, Yes, Yes]),
        ("runner_down", [Yes, Yes, Yes, Yes]),
        (
            "runner_cycle",
            [Yes, NOT_RESTARTED_IN_PLACE, Yes, NOT_RESTARTED_IN_PLACE],
        ),
        (
            "runner_supervise",
            [Yes, NOT_RESTARTED_IN_PLACE, Yes, NOT_RESTARTED_IN_PLACE],
        ),
        ("runner_uninstall", [NOT_TAKEN_OFF, Yes, NOT_TAKEN_OFF, Yes]),
        (
            "runner_forward",
            [
                No {
                    rule: Rule::HostSharedNetwork,
                    why: "a simulator shares this machine's loopback, so its runner's port is already on 127.0.0.1",
                    instead: "reach the runner on the port `smix runner up` printed",
                },
                FORWARDED_BY_ADB,
                Yes,
                FORWARDED_BY_ADB,
            ],
        ),
        (
            "capsule_up",
            [
                Yes,
                No {
                    rule: Rule::AnotherCommandDoesIt,
                    why: "a capsule is a boot without a window plus a runner, and an emulator gets the two from two commands",
                    instead: "`smix sim boot --device <device>`, then `smix runner up --device <device> --platform android`",
                },
                No {
                    rule: Rule::OwnerDevicePower,
                    why: BOOTED_BY_ITS_OWNER,
                    instead: "`smix runner up --device <device> --app <BUNDLE-ID>`",
                },
                No {
                    rule: Rule::OwnerDevicePower,
                    why: BOOTED_BY_ITS_OWNER,
                    instead: "`smix runner up --device <device> --platform android`",
                },
            ],
        ),
        (
            "capsule_down",
            [Yes, NO_CAPSULE_THERE, NO_CAPSULE_THERE, NO_CAPSULE_THERE],
        ),
    ]
};

/// What one such command does on one kind of device, or `None` if the
/// table has no row for it.
#[must_use]
pub fn runner_availability(command: &str, kind: DeviceKind) -> Option<Availability> {
    let idx = DeviceKind::ALL.iter().position(|k| *k == kind)?;
    RUNNER_PLATFORMS
        .iter()
        .find(|(name, _)| *name == command)
        .map(|(_, row)| row[idx])
}

#[cfg(test)]
mod tests;
