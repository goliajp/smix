//! The Android devices adb lists, as `sim list` shows them.

use super::{AndroidDevice, load_registry, may_ask_release};

/// Every Android device adb can see, with its OS release.
///
/// A machine with no adb has no Android devices, which is the truthful
/// answer rather than an error. An adb that is here and gave no list is
/// the error: what it has is not known.
pub(crate) fn android_devices() -> Result<Vec<AndroidDevice>, smix_adb::AdbError> {
    use smix_adb::listing::{devices, empty_without_adb};
    let registry = load_registry().registry;
    let listed = empty_without_adb(devices())?;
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
