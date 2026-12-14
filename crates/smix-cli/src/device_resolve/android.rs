//! The Android devices adb lists, as `sim list` shows them.

use super::{AndroidDevice, load_registry, may_ask_release};

/// Every Android device adb can see, with its OS release.
///
/// A machine with no adb has no Android devices, which is the truthful
/// answer rather than an error — the same way `simctl_knows` answers no
/// on a machine with no Xcode. An adb that ran out of time is the error:
/// what it has is not known.
pub(crate) fn android_devices() -> Result<Vec<AndroidDevice>, smix_adb::AdbError> {
    use smix_adb::listing::{devices, unless_ran_out};
    let registry = load_registry().registry;
    let listed = unless_ran_out(devices())?;
    Ok(listed
        .into_iter()
        .map(|(serial, state, model)| {
            let registered = registry.lookup(&serial).is_some();
            let release = if may_ask_release(&serial, registered) {
                smix_adb::listing::os_release(&serial).map(Option::unwrap_or_default)
            } else {
                Ok(String::new())
            };
            AndroidDevice {
                serial,
                state,
                model,
                release,
                registered,
            }
        })
        .collect())
}
