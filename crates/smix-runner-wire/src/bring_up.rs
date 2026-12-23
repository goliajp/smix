//! The commands a hint gives for bringing a runner up, and for putting the
//! one this smix ships in place of another.
//!
//! `runner up` alone does not replace a runner that answers: on iOS it
//! compares the device and the app and not the version, and on Android it
//! keeps one that does not say its version. So a hint about an older
//! runner stops it first, on both platforms.
//!
//! Where the platform is known, the one command for it; where it is not,
//! the command with when to add `--platform android`.

macro_rules! up_ios {
    () => {
        "`smix runner up --device <device> --app <bundle-id>`"
    };
}

macro_rules! up_android {
    () => {
        "`smix runner up --device <device> --platform android --app <bundle-id>`"
    };
}

macro_rules! up_either {
    () => {
        concat!(
            up_ios!(),
            " (with `--platform android` for an Android device that is not registered)"
        )
    };
}

macro_rules! replace_with {
    ($up:expr) => {
        concat!("`smix runner down --device <device>`, then ", $up)
    };
}

/// Brings a runner up, where the platform is not known.
pub const RUNNER_UP: &str = up_either!();
/// Brings a runner up on an Apple device.
pub const RUNNER_UP_IOS: &str = up_ios!();
/// Brings a runner up on an Android device, registered or not.
pub const RUNNER_UP_ANDROID: &str = up_android!();
/// Puts this smix's runner in place of the one there, where the platform
/// is not known.
pub const REPLACE_RUNNER: &str = replace_with!(up_either!());
/// Puts this smix's runner in place of the one on an Apple device.
pub const REPLACE_RUNNER_IOS: &str = replace_with!(up_ios!());
/// Puts this smix's runner in place of the one on an Android device,
/// registered or not.
pub const REPLACE_RUNNER_ANDROID: &str = replace_with!(up_android!());
