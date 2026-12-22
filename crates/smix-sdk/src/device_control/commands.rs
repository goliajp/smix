use super::reasons::*;
use super::*;

/// What each CLI command that is not a [`DeviceControl`] method does on
/// each kind of device, in [`DeviceKind::ALL`] order, like
/// [`ACTION_PLATFORMS`].
///
/// Between them the two tables hold every `smix sim` command that acts on
/// a device, each in one row. A row is here because the trait has no
/// method for it: powering a device, the settings of the whole device, a
/// log printed as it arrives.
///
/// `app_log`: its Android cells read logcat over adb, which addresses an
/// emulator and a registered phone alike. Its Apple cells are refusals:
/// smix reads an iOS log only through `simctl spawn <udid> log stream`,
/// and the phone's refusal names what devicectl has, which
/// `a-refusal-devicectl-outgrew` checks against the installed devicectl.
pub const COMMAND_PLATFORMS: &[(&str, [Availability; 4])] = {
    use Availability::{RefusedByName as No, Works as Yes};
    use RefusalRule as Rule;

    const POWER_IS_THE_OWNERS: Availability = No {
        rule: Rule::OwnerDevicePower,
        why: "whether a physical device is on is its owner's to decide",
        instead: "press its power button, or use a simulator or an emulator",
    };
    const EXISTENCE_IS_THE_OWNERS: Availability = No {
        rule: Rule::OwnerDevicePower,
        why: "a physical device is not something smix makes or removes",
        instead: "take it off this machine's list with `smix sim unregister`",
    };
    const ERASING_IS_THE_OWNERS: Availability = No {
        rule: Rule::OwnerDevicePower,
        why: "erasing a physical device takes everything its owner has on it",
        instead: "take the app's own data away with `smix sim uninstall`, or use a simulator",
    };
    const STATE_IS_THE_OWNERS: Availability = No {
        rule: Rule::OwnerDeviceState,
        why: "this is state of the whole device, and on a physical one that is its owner's",
        instead: BY_HAND_OR_VIRTUAL,
    };
    const NOTIFICATIONS_ARE_THE_OWNERS: Availability = No {
        rule: Rule::OwnerDeviceState,
        why: "the notifications of a physical device are its owner's",
        instead: "look at them on the device, or use a simulator or an emulator",
    };
    const NOT_TURNED_ON_A_DEVICE: Availability = No {
        rule: Rule::UnverifiedOnDevice,
        why: "turning a physical device goes through its runner, and smix has not checked such a turn on one",
        instead: "turn the device by hand, or use a simulator or an emulator",
    };
    const NOT_SIMCTL_S: Availability = No {
        rule: Rule::SimctlOnly,
        why: "this hands its arguments to `xcrun simctl`, which knows simulators and nothing else",
        instead: "run the platform's own tool: `adb -s <serial>` for Android, `xcrun devicectl` for a physical iPhone or iPad",
    };

    &[
        (
            "power_on",
            [Yes, Yes, POWER_IS_THE_OWNERS, POWER_IS_THE_OWNERS],
        ),
        (
            "power_off",
            [Yes, Yes, POWER_IS_THE_OWNERS, POWER_IS_THE_OWNERS],
        ),
        (
            "erase",
            [
                Yes,
                No {
                    rule: Rule::NotWiredYet,
                    why: "smix erases a simulator through simctl, and is not wired to wipe an emulator's data",
                    instead: "wipe it in Android Studio's Device Manager; one `smix sim create` made can be shut down, deleted with `smix sim delete` and made again",
                },
                ERASING_IS_THE_OWNERS,
                ERASING_IS_THE_OWNERS,
            ],
        ),
        (
            "delete",
            [Yes, Yes, EXISTENCE_IS_THE_OWNERS, EXISTENCE_IS_THE_OWNERS],
        ),
        (
            "repair_posterboard",
            [
                Yes,
                No {
                    rule: Rule::NoSuchConcept,
                    why: ANDROID_HAS_NO_POSTERBOARD,
                    instead: NOTHING_TO_REPAIR,
                },
                No {
                    rule: Rule::NoDeviceTool,
                    why: "smix rebuilds the store in a simulator's data folder on this Mac, and a physical device keeps its own out of reach",
                    instead: "choose the wallpaper again in Settings on the device",
                },
                No {
                    rule: Rule::NoSuchConcept,
                    why: ANDROID_HAS_NO_POSTERBOARD,
                    instead: NOTHING_TO_REPAIR,
                },
            ],
        ),
        (
            "set_posture",
            [
                Yes,
                No {
                    rule: Rule::NotWiredYet,
                    why: "smix folds a foldable simulator through CoreSimulator, and is not wired to an emulator's hinge",
                    instead: "fold it with the emulator's own controls",
                },
                No {
                    rule: Rule::NoDeviceTool,
                    why: FOLDED_BY_ITS_OWNER,
                    instead: FOLD_IT_BY_HAND,
                },
                No {
                    rule: Rule::NoDeviceTool,
                    why: FOLDED_BY_ITS_OWNER,
                    instead: FOLD_IT_BY_HAND,
                },
            ],
        ),
        ("lock", [Yes, Yes, STATE_IS_THE_OWNERS, STATE_IS_THE_OWNERS]),
        (
            "notifications",
            [
                Yes,
                Yes,
                NOTIFICATIONS_ARE_THE_OWNERS,
                NOTIFICATIONS_ARE_THE_OWNERS,
            ],
        ),
        (
            "open_notification",
            [
                Yes,
                Yes,
                NOTIFICATIONS_ARE_THE_OWNERS,
                NOTIFICATIONS_ARE_THE_OWNERS,
            ],
        ),
        (
            "turn",
            [Yes, Yes, NOT_TURNED_ON_A_DEVICE, NOT_TURNED_ON_A_DEVICE],
        ),
        (
            "accessibility",
            [Yes, Yes, STATE_IS_THE_OWNERS, STATE_IS_THE_OWNERS],
        ),
        (
            "settings",
            [Yes, Yes, STATE_IS_THE_OWNERS, STATE_IS_THE_OWNERS],
        ),
        (
            "navigation",
            [
                No {
                    rule: Rule::NoSuchConcept,
                    why: IOS_HAS_NO_NAVIGATION_MODES,
                    instead: "leave this out for an iOS device",
                },
                Yes,
                No {
                    rule: Rule::NoSuchConcept,
                    why: IOS_HAS_NO_NAVIGATION_MODES,
                    instead: "leave this out for an iOS device",
                },
                STATE_IS_THE_OWNERS,
            ],
        ),
        (
            "split_screen",
            [
                No {
                    rule: Rule::NoSuchConcept,
                    why: IOS_HAS_NO_SPLIT_FROM_OUTSIDE,
                    instead: "arrange the windows with gestures in the flow, or use an emulator",
                },
                Yes,
                No {
                    rule: Rule::NoSuchConcept,
                    why: IOS_HAS_NO_SPLIT_FROM_OUTSIDE,
                    instead: "arrange the windows with gestures in the flow, or use an emulator",
                },
                STATE_IS_THE_OWNERS,
            ],
        ),
        (
            "hardware_keyboard",
            [
                Yes,
                No {
                    rule: Rule::NotWiredYet,
                    why: "smix presses keys on a simulator's hardware keyboard through CoreSimulator, and this command is not wired to an emulator's",
                    instead: PRESS_KEY_THROUGH_THE_RUNNER,
                },
                No {
                    rule: Rule::NoDeviceTool,
                    why: "a physical device's hardware keyboard is one somebody connects; nothing on this machine presses its keys",
                    instead: PRESS_KEY_THROUGH_THE_RUNNER,
                },
                No {
                    rule: Rule::NoDeviceTool,
                    why: "a physical device's hardware keyboard is one somebody connects; nothing on this machine presses its keys",
                    instead: PRESS_KEY_THROUGH_THE_RUNNER,
                },
            ],
        ),
        (
            "app_log",
            [
                No {
                    rule: Rule::NotWiredYet,
                    why: "`sim log` reads Android's logcat, and a simulator's log is the unified log, which this command is not wired to",
                    instead: "read it with `xcrun simctl spawn <udid> log stream --predicate 'subsystem == \"<bundle id>\"'`",
                },
                Yes,
                No {
                    rule: Rule::NoDeviceTool,
                    why: "smix reads an iOS log only through `simctl spawn <udid> log stream`, a CoreSimulator facility, and devicectl has no verb that reads a device's log: `device process launch --console` relays only the output of an app it launches, and `device sysdiagnose` gathers an archive",
                    instead: "read the device's log in Console.app on this Mac, with the device chosen in its sidebar",
                },
                Yes,
            ],
        ),
        ("exec", [Yes, NOT_SIMCTL_S, NOT_SIMCTL_S, NOT_SIMCTL_S]),
    ]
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
