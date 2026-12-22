//! Why a kind of device refuses an action, and what to do instead.

// Reasons, written once. Several actions are refused for the same
// reason on the same device, and repeating the sentence is how two
// of them come to disagree.
pub(super) const NO_DEVICECTL_VERB: &str = "devicectl has no verb for it, and it is a CoreSimulator facility with no counterpart on a device";
pub(super) const THROUGH_RUNNER: &str =
    "do it through the runner session, which behaves the same on a phone as on a simulator";
pub(super) const USERS_OWN_DEVICE: &str = "on a device this is the owner's own data, and Apple exposes no way to take it away from outside";
pub(super) const BY_HAND: &str =
    "do it by hand on the device, or use a simulator for the run that needs it set";
pub(super) const ANDROID_HAS_NO_SUCH_IDEA: &str = "Android has no equivalent of this iOS facility";
pub(super) const NO_SENSOR_TO_LAY: &str = "an Apple device's orientation is set by the runner, and there is no motion sensor to set from outside";
pub(super) const TURNED_BY_THE_RUNNER: &str =
    "`setOrientation` turns it through the runner, which is the whole of the turn here";
pub(super) const TURN_IT_BY_HAND: &str =
    "turn the device by hand, or use an emulator, whose sensor smix lays through its console";
pub(super) const EMULATOR_CONSOLE_ONLY: &str =
    "the emulator console provides this and a handset does not";
pub(super) const ANDROID_CLIPBOARD_IS_SEALED: &str = "since Android 10 the clipboard is readable and writable only by the app in the foreground, and the test runner is not it";
// Not "cannot": a simulator needs no route because it is already on
// this side of one. Refusing with the reason a caller can act on is
// the difference between a dead end and an answer.
pub(super) const SIMULATOR_SHARES_THIS_HOST: &str =
    "a simulator shares this machine's network stack, so there is no channel to open";
pub(super) const SIMULATOR_USE_LOOPBACK: &str = "reach the service at 127.0.0.1:<port> from inside the simulator — it is the same loopback this machine's service is bound to";
pub(super) const NO_REVERSE_OVER_USB: &str = "Apple's USB channel carries host-to-device connections only, and exposes nothing in the other direction";
pub(super) const PUT_IT_ON_THE_LAN: &str = "bind the service to an address the phone can reach over the network and name that address in the app under test";
// A simulator's screen is drawn by the host and never sleeps, so
// there is no sleeping to undo and nothing to hold awake.
pub(super) const SIMULATOR_NEVER_SLEEPS: &str =
    "a simulator's screen is drawn by this machine and never sleeps";
pub(super) const NOTHING_TO_DO_ON_A_SIMULATOR: &str =
    "nothing needs doing — a simulator is always awake and stays that way";
pub(super) const NO_DEVICECTL_POWER_VERB: &str =
    "devicectl can read a device's lock state but has no verb that changes it";
pub(super) const WAKE_IT_BY_HAND: &str = "press the side button, or check `xcrun devicectl device info lockState` to see where it stands";
pub(super) const NO_DEVICECTL_DISPLAY_SETTING: &str =
    "devicectl exposes no display or auto-lock setting";
pub(super) const SET_AUTOLOCK_BY_HAND: &str =
    "set Settings > Display & Brightness > Auto-Lock to Never on the device";
// Neither Apple tool answers "which app is in front". simctl has no
// verb at all, and devicectl's `info processes` lists what is
// running without saying which one the user is looking at.
pub(super) const NO_FRONTMOST_FROM_SIMCTL: &str =
    "simctl has no verb that reports which app is in front";
pub(super) const NO_FRONTMOST_FROM_DEVICECTL: &str =
    "devicectl lists a device's processes but does not say which one is frontmost";
pub(super) const ASK_THE_RUNNER_WHAT_IT_SEES: &str =
    "ask the runner instead — `smix tree --device <udid>` names the app it read the screen from";
pub(super) const DEVICE_CRASHES_STAY_ON_THE_DEVICE: &str = "crash reports stay on the device and devicectl has no verb that reads them (`sysdiagnose` gathers an archive, which is a different thing)";
pub(super) const USE_XCODE_DEVICES_WINDOW: &str =
    "download them with Xcode's Window > Devices and Simulators";
pub(super) const BY_HAND_OR_VIRTUAL: &str =
    "do it by hand on the device, or use a simulator or an emulator";
pub(super) const ANDROID_HAS_NO_POSTERBOARD: &str =
    "PosterBoard is iOS's wallpaper process, and Android has none";
pub(super) const NOTHING_TO_REPAIR: &str = "nothing needs repairing on an Android device";
pub(super) const FOLDED_BY_ITS_OWNER: &str =
    "a physical device is folded by hand, and smix has no path to its hinge";
pub(super) const FOLD_IT_BY_HAND: &str =
    "fold the device by hand, or use a foldable simulator (iPhone Duo)";
pub(super) const IOS_HAS_NO_NAVIGATION_MODES: &str =
    "iOS has one way of moving between apps, and no three-button navigation to switch to";
pub(super) const IOS_HAS_NO_SPLIT_FROM_OUTSIDE: &str =
    "iOS has no split screen that can be asked for from outside the device";
pub(super) const PRESS_KEY_THROUGH_THE_RUNNER: &str =
    "send the keys the runner has with `smix press-key <key> --device <device>`";
