use super::*;
use crate::android_device::AndroidDeviceControl;
use crate::devicectl_device::DevicectlClient;
use crate::ios_device::IosDeviceControl;
use crate::user_state::UserStateGuard;

/// The control that drives the device `id` of `kind`: `simctl`, `adb` or
/// `devicectl`.
///
/// A phone's comes behind a [`UserStateGuard`], so a caller that uses it
/// without an [`crate::App`] is asked for the phone's opt-in as well.
#[must_use]
pub fn for_kind(kind: DeviceKind, id: &str) -> Box<dyn DeviceControl> {
    match kind {
        DeviceKind::Simulator => Box::new(IosDeviceControl::new()),
        DeviceKind::Emulator => Box::new(AndroidDeviceControl::new()),
        DeviceKind::PhysicalAndroid => {
            Box::new(UserStateGuard::new(Box::new(AndroidDeviceControl::new())))
        }
        DeviceKind::PhysicalIos => {
            Box::new(UserStateGuard::new(Box::new(DevicectlClient::new(id))))
        }
    }
}
