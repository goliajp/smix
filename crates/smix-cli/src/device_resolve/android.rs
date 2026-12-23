//! The Android devices adb lists, as `sim list` shows them.

use super::{AndroidDevice, load_registry, may_ask_release};
use crate::CliError;
use crate::host;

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

/// Does `adb` list a device with this serial, ready to drive? Case is
/// preserved — `adb` matches serials verbatim. An adb that gave no list is
/// an error: the device may be running.
pub(crate) fn adb_knows(serial: &str) -> Result<bool, CliError> {
    let known = host::host().adb_knows(serial);
    known.map_err(|e| CliError::host(running_unread(serial, e)))
}

/// What is said of `device` when adb gave no list to look for it in.
pub(crate) fn running_unread(device: &str, why: &smix_adb::AdbError) -> String {
    format!(
        "whether {device} is running could not be read: {why}. Run the command again once \
         `adb devices` answers"
    )
}
