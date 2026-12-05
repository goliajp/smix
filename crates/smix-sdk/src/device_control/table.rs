use super::*;

/// Which actions each kind of device can carry out.
///
/// The gap this closes is not that the refusals were missing —
/// `DevicectlClient` already refused seventeen of these by name. It is
/// that they were seventeen sentences in seventeen method bodies, with
/// nothing able to say whether the set was complete, and with the other
/// three kinds of device never asked the question at all. §9 #1 has
/// required loud refusal since physical devices landed, and nothing was
/// watching it.
///
/// Rows are in [`DeviceKind::ALL`] order. The reconciliation tests below
/// hold three things: every trait method has a row, no row names a
/// method that does not exist, and every refusal on `PhysicalIos` is one
/// `DevicectlClient` actually makes — so the table cannot drift from the
/// code it describes.
///
/// What a cell encodes is a **fact about the code**: is there an
/// implementation for this kind of device. Whether it works on hardware
/// somebody is holding is a different question, and e2e answers that
/// one. Filling cells with "nobody has measured this" would refuse
/// paths that work today.
///
/// The other direction holds too: a verb that devicectl has and smix does
/// not drive is still a refusal, but the refusal has to name the verb.
/// Xcode 27's devicectl grew `capture screenshot`, `pasteboard copy` and
/// `simulate location route` while six cells here said devicectl could
/// not; `a-refusal-devicectl-outgrew` asks the installed devicectl so
/// that cannot happen quietly again. All six are driven as of 10.2, so no
/// cell is in that state today; the rule is for the next one.
pub const ACTION_PLATFORMS: &[(&str, [Availability; 4])] = {
    use Availability::{RefusedByName as No, Works as Yes};

    // Reasons, written once. Several actions are refused for the same
    // reason on the same device, and repeating the sentence is how two
    // of them come to disagree.
    const NO_DEVICECTL_VERB: &str = "devicectl has no verb for it, and it is a CoreSimulator facility with no counterpart on a device";
    const THROUGH_RUNNER: &str =
        "do it through the runner session, which behaves the same on a phone as on a simulator";
    const USERS_OWN_DEVICE: &str = "on a device this is the owner's own data, and Apple exposes no way to take it away from outside";
    const BY_HAND: &str =
        "do it by hand on the device, or use a simulator for the run that needs it set";
    const ANDROID_HAS_NO_SUCH_IDEA: &str = "Android has no equivalent of this iOS facility";
    const NO_SENSOR_TO_LAY: &str = "an Apple device's orientation is set by the runner, and there is no motion sensor to set from outside";
    const TURNED_BY_THE_RUNNER: &str =
        "`setOrientation` turns it through the runner, which is the whole of the turn here";
    const EMULATOR_CONSOLE_ONLY: &str = "the emulator console provides this and a handset does not";
    const ANDROID_CLIPBOARD_IS_SEALED: &str = "since Android 10 the clipboard is readable and writable only by the app in the foreground, and the test runner is not it";
    // Not "cannot": a simulator needs no route because it is already on
    // this side of one. Refusing with the reason a caller can act on is
    // the difference between a dead end and an answer.
    const SIMULATOR_SHARES_THIS_HOST: &str =
        "a simulator shares this machine's network stack, so there is no channel to open";
    const SIMULATOR_USE_LOOPBACK: &str = "reach the service at 127.0.0.1:<port> from inside the simulator — it is the same loopback this machine's service is bound to";
    const NO_REVERSE_OVER_USB: &str = "Apple's USB channel carries host-to-device connections only, and exposes nothing in the other direction";
    const PUT_IT_ON_THE_LAN: &str = "bind the service to an address the phone can reach over the network and name that address in the app under test";
    // A simulator's screen is drawn by the host and never sleeps, so
    // there is no sleeping to undo and nothing to hold awake.
    const SIMULATOR_NEVER_SLEEPS: &str =
        "a simulator's screen is drawn by this machine and never sleeps";
    const NOTHING_TO_DO_ON_A_SIMULATOR: &str =
        "nothing needs doing — a simulator is always awake and stays that way";
    const NO_DEVICECTL_POWER_VERB: &str =
        "devicectl can read a device's lock state but has no verb that changes it";
    const WAKE_IT_BY_HAND: &str = "press the side button, or check `xcrun devicectl device info lockState` to see where it stands";
    const NO_DEVICECTL_DISPLAY_SETTING: &str = "devicectl exposes no display or auto-lock setting";
    const SET_AUTOLOCK_BY_HAND: &str =
        "set Settings > Display & Brightness > Auto-Lock to Never on the device";
    // Neither Apple tool answers "which app is in front". simctl has no
    // verb at all, and devicectl's `info processes` lists what is
    // running without saying which one the user is looking at.
    const NO_FRONTMOST_FROM_SIMCTL: &str = "simctl has no verb that reports which app is in front";
    const NO_FRONTMOST_FROM_DEVICECTL: &str =
        "devicectl lists a device's processes but does not say which one is frontmost";
    const ASK_THE_RUNNER_WHAT_IT_SEES: &str = "ask the runner instead — `smix tree --device <udid>` names the app it read the screen from";
    const DEVICE_CRASHES_STAY_ON_THE_DEVICE: &str = "crash reports stay on the device and devicectl has no verb that reads them (`sysdiagnose` gathers an archive, which is a different thing)";
    const USE_XCODE_DEVICES_WINDOW: &str =
        "download them with Xcode's Window > Devices and Simulators";

    &[
        // Metadata about the binding, not an action on a device.
        ("platform", [Yes, Yes, Yes, Yes]),
        ("as_ios_simctl", [Yes, Yes, Yes, Yes]),
        // `None` where a launch cannot be told apart from a finished one.
        ("take_launch_note", [Yes, Yes, Yes, Yes]),
        // The app under test. This half is what "physical devices are a
        // first-class backend" rests on, and it is whole.
        ("launch", [Yes, Yes, Yes, Yes]),
        ("launch_with_args", [Yes, Yes, Yes, Yes]),
        ("install", [Yes, Yes, Yes, Yes]),
        ("uninstall", [Yes, Yes, Yes, Yes]),
        ("open_url", [Yes, Yes, Yes, Yes]),
        (
            "terminate",
            [
                Yes,
                Yes,
                No {
                    why: "devicectl stops processes by pid and cannot find the pid of a running app from its bundle id",
                    instead: THROUGH_RUNNER,
                },
                Yes,
            ],
        ),
        (
            "send_push",
            [
                Yes,
                No {
                    why: ANDROID_HAS_NO_SUCH_IDEA,
                    instead: "deliver the notification through the app's own push path",
                },
                No {
                    why: "a real push has to come from APNs; devicectl cannot inject one",
                    instead: "send it through APNs, or use a simulator",
                },
                No {
                    why: ANDROID_HAS_NO_SUCH_IDEA,
                    instead: "deliver the notification through the app's own push path",
                },
            ],
        ),
        // Reads.
        (
            "screenshot",
            // A phone answers this since 10.2: `devicectl device capture
            // screenshot`, driven and read back on an iPhone on iOS 26.6.2
            // (2026-09-19, 1179x2556). The device must list
            // `com.apple.coredevice.feature.capturescreenshot`.
            [Yes, Yes, Yes, Yes],
        ),
        (
            "capture_bgra",
            [
                Yes,
                Yes,
                No {
                    why: "surface capture is a CoreSimulator facility with no device counterpart",
                    instead: THROUGH_RUNNER,
                },
                Yes,
            ],
        ),
        // The device's own state. This is where the gap is, and it is
        // wide: driving is complete, arranging the device is nearly
        // absent.
        (
            "set_animations_quiet",
            [
                Yes,
                Yes,
                No {
                    why: NO_DEVICECTL_VERB,
                    instead: BY_HAND,
                },
                Yes,
            ],
        ),
        (
            "pasteboard_set",
            [
                Yes,
                No {
                    why: ANDROID_CLIPBOARD_IS_SEALED,
                    instead: "type the text into the field instead of pasting it",
                },
                // `devicectl device pasteboard copy`, text on stdin. Read back
                // byte for byte on an iPhone (iOS 26.6.2, Xcode 27.0).
                Yes,
                No {
                    why: ANDROID_CLIPBOARD_IS_SEALED,
                    instead: "type the text into the field instead of pasting it",
                },
            ],
        ),
        (
            "pasteboard_get",
            [
                Yes,
                No {
                    why: ANDROID_CLIPBOARD_IS_SEALED,
                    instead: "assert on what the app renders instead of on the clipboard",
                },
                // `devicectl device pasteboard paste`: stdout is the text, and
                // its JSON says how many bytes that should be.
                Yes,
                No {
                    why: ANDROID_CLIPBOARD_IS_SEALED,
                    instead: "assert on what the app renders instead of on the clipboard",
                },
            ],
        ),
        (
            "add_media",
            [
                Yes,
                Yes,
                No {
                    why: NO_DEVICECTL_VERB,
                    instead: "put the file on the device by hand, or use a simulator",
                },
                Yes,
            ],
        ),
        (
            "location_set",
            [
                Yes,
                Yes,
                // `devicectl device simulate location coordinate`; what devicectl
                // says it set is held against what was sent. A phone keeps the
                // location until `simulate location clear`.
                Yes,
                No {
                    why: EMULATOR_CONSOLE_ONLY,
                    instead: BY_HAND,
                },
            ],
        ),
        (
            "location_start",
            [
                Yes,
                Yes,
                // `devicectl device simulate location route --route-file`: returns
                // at once and the device keeps travelling.
                Yes,
                No {
                    why: EMULATOR_CONSOLE_ONLY,
                    instead: BY_HAND,
                },
            ],
        ),
        (
            // The way back. A simulated location outlives the flow that
            // set it and the runner that drove it — on a phone it
            // outlives the cable — so a verb that can set one without a
            // verb that can put it back leaves the device lying to every
            // app on it, and smix with no way to stop.
            "location_clear",
            [
                Yes,
                // The emulator console has no inverse of `geo fix`, and
                // an emulator has no real position to be handed back to
                // — so here this stops the walk smix started and leaves
                // the device standing where it was. That is the whole of
                // what can be done, and it is the half a flow needs:
                // without it a `travel` keeps walking into the next test.
                Yes,
                // `devicectl device simulate location clear`, which answers
                // `cleared: true` whether or not anything was being
                // simulated. So it is an instruction carried out, not a
                // reading: what it proves is that the device accepted it.
                Yes,
                No {
                    why: EMULATOR_CONSOLE_ONLY,
                    instead: BY_HAND,
                },
            ],
        ),
        (
            "set_permission",
            [
                Yes,
                Yes,
                No {
                    why: "TCC grants on a device are the owner's, and devicectl has no equivalent of `simctl privacy`",
                    instead: "grant it on the device the first time the app asks",
                },
                Yes,
            ],
        ),
        (
            "start_recording",
            // Implemented since 10.2 over `devicectl device capture
            // screen-record`, and the cell says so. Whether a given
            // device can be recorded is the device's to answer: it lists
            // `com.apple.coredevice.feature.screenrecording` or it does
            // not, and one that does not is refused by name before
            // anything is started. Measured 2026-09-19: a booted simulator
            // lists it; an iPhone on iOS 26.6.2 does not.
            [Yes, Yes, Yes, Yes],
        ),
        ("stop_recording", [Yes, Yes, Yes, Yes]),
        ("recording_pid", [Yes, Yes, Yes, Yes]),
        // A route from the device back to a service on this machine.
        // The two Apple cells refuse for opposite reasons — one because
        // there is nothing to open, one because nothing can be opened —
        // and both say where the caller should go instead.
        (
            "reverse_port",
            [
                No {
                    why: SIMULATOR_SHARES_THIS_HOST,
                    instead: SIMULATOR_USE_LOOPBACK,
                },
                Yes,
                No {
                    why: NO_REVERSE_OVER_USB,
                    instead: PUT_IT_ON_THE_LAN,
                },
                Yes,
            ],
        ),
        (
            "reverse_port_remove",
            [
                No {
                    why: SIMULATOR_SHARES_THIS_HOST,
                    instead: SIMULATOR_USE_LOOPBACK,
                },
                Yes,
                No {
                    why: NO_REVERSE_OVER_USB,
                    instead: PUT_IT_ON_THE_LAN,
                },
                Yes,
            ],
        ),
        // Arranging a handset so a run can reach it, and asking it what
        // it is doing. Android on both counts: neither Apple tool has a
        // verb for any of the four, and each cell says which tool was
        // asked and what it answered instead.
        (
            "wake",
            [
                No {
                    why: SIMULATOR_NEVER_SLEEPS,
                    instead: NOTHING_TO_DO_ON_A_SIMULATOR,
                },
                Yes,
                No {
                    why: NO_DEVICECTL_POWER_VERB,
                    instead: WAKE_IT_BY_HAND,
                },
                Yes,
            ],
        ),
        (
            "set_stay_awake",
            [
                No {
                    why: SIMULATOR_NEVER_SLEEPS,
                    instead: NOTHING_TO_DO_ON_A_SIMULATOR,
                },
                Yes,
                No {
                    why: NO_DEVICECTL_DISPLAY_SETTING,
                    instead: SET_AUTOLOCK_BY_HAND,
                },
                Yes,
            ],
        ),
        (
            "lay_for_orientation",
            [
                No {
                    why: NO_SENSOR_TO_LAY,
                    instead: TURNED_BY_THE_RUNNER,
                },
                Yes,
                No {
                    why: NO_SENSOR_TO_LAY,
                    instead: TURNED_BY_THE_RUNNER,
                },
                No {
                    why: EMULATOR_CONSOLE_ONLY,
                    instead: TURNED_BY_THE_RUNNER,
                },
            ],
        ),
        (
            "frontmost_app",
            [
                No {
                    why: NO_FRONTMOST_FROM_SIMCTL,
                    instead: ASK_THE_RUNNER_WHAT_IT_SEES,
                },
                Yes,
                No {
                    why: NO_FRONTMOST_FROM_DEVICECTL,
                    instead: ASK_THE_RUNNER_WHAT_IT_SEES,
                },
                Yes,
            ],
        ),
        (
            "crash_reports",
            // A simulator's reports share this machine's folder with every
            // other's, but each names the coalition it ran in
            // (`com.apple.CoreSimulator.SimDevice.<UDID>`), so one
            // simulator's are its own to read.
            [
                Yes,
                Yes,
                No {
                    why: DEVICE_CRASHES_STAY_ON_THE_DEVICE,
                    instead: USE_XCODE_DEVICES_WINDOW,
                },
                Yes,
            ],
        ),
        // Taking data away. Most of these should not exist on somebody's
        // own phone, which is a reason and not an accident.
        (
            "keychain_reset",
            [
                Yes,
                No {
                    why: ANDROID_HAS_NO_SUCH_IDEA,
                    instead: "clear the app's data, which takes its credentials with it",
                },
                No {
                    why: USERS_OWN_DEVICE,
                    instead: "sign out inside the app, or use a simulator",
                },
                No {
                    why: ANDROID_HAS_NO_SUCH_IDEA,
                    instead: "clear the app's data, which takes its credentials with it",
                },
            ],
        ),
        (
            "privacy_reset_all",
            [
                Yes,
                Yes,
                No {
                    why: USERS_OWN_DEVICE,
                    instead: "revoke the permissions in Settings, or use a simulator",
                },
                Yes,
            ],
        ),
        (
            "clear_app_sandbox",
            [
                Yes,
                Yes,
                No {
                    why: "devicectl can uninstall an app but cannot empty its container in place",
                    instead: "uninstall and install again, which empties it",
                },
                Yes,
            ],
        ),
        (
            "user_defaults_delete",
            [
                Yes,
                No {
                    why: ANDROID_HAS_NO_SUCH_IDEA,
                    instead: "clear the app's data, which takes its preferences with it",
                },
                No {
                    why: "a device's defaults live inside the app container, which devicectl cannot write",
                    instead: "uninstall and install again, which empties them",
                },
                No {
                    why: ANDROID_HAS_NO_SUCH_IDEA,
                    instead: "clear the app's data, which takes its preferences with it",
                },
            ],
        ),
    ]
};
