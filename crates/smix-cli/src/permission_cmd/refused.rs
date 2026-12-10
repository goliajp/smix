//! A permission typed for a kind of device that has nothing to set for it.
//!
//! Asked before the device is looked for: the kind of a registered device
//! is in its record, so the answer is the same whether or not it is
//! running. The SDK skips a permission of the other platform so that a
//! cross-platform flow runs on; a command naming one device and one
//! permission says no.

use crate::CliError;
use crate::not_for_this_kind::Typed;
use smix_sdk::device_control::Permission;

/// Why `permission` cannot be changed on a simulator (`ios`) or on an
/// Android device.
pub(super) fn for_this_kind(ios: bool, permission: Permission) -> Result<(), CliError> {
    let name = permission.name();
    if ios && permission.to_simctl().is_none() {
        return Err(CliError::not_for_this_kind(
            Typed::PermissionOfAnotherPlatform,
            format!("{name} is an Android permission; a simulator has nothing to set for it"),
        ));
    }
    if !ios && permission.to_android().is_none() {
        return Err(CliError::not_for_this_kind(
            Typed::PermissionOfAnotherPlatform,
            format!("{name} is an iOS permission; an Android device has nothing to set for it"),
        ));
    }
    match smix_sdk::not_settable_on_a_simulator(permission).filter(|_| ios) {
        Some(why) => Err(CliError::not_for_this_kind(
            Typed::PermissionASimulatorCannotBeTold,
            why,
        )),
        None => Ok(()),
    }
}
