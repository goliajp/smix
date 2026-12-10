//! What a refused `simctl privacy` call means, said so it can be acted on.

use crate::{Permission, PermissionAction};
use smix_simctl::{DeviceControlError, SimctlClient, SimctlPermission};

/// Why `permission` is not sent to a simulator at all, for the ones it
/// is not: `simctl privacy` has no service by these names (it answers
/// `Operation not permitted` whatever the action; read on iOS 27
/// simulators, Xcode 27, 2026-12-10), and smix changes them by no other
/// route. Notifications, which `simctl privacy` refuses as well, are
/// changed through SpringBoard and are not in this list.
#[must_use]
pub fn not_settable_on_a_simulator(permission: Permission) -> Option<String> {
    use SimctlPermission as P;
    match permission.to_simctl()? {
        P::Bluetooth | P::Health | P::Faceid | P::HomeKit => Some(format!(
            "{name} cannot be set on a simulator: the simulator's privacy tool (`simctl \
             privacy`) has no service for {name}, and smix has no other way to change it \
             there. Nothing was sent",
            name = permission.name()
        )),
        P::Camera
        | P::Microphone
        | P::Photos
        | P::Contacts
        | P::AddressBook
        | P::Calendar
        | P::Reminders
        | P::Media
        | P::Motion
        | P::Location
        | P::LocationAlways
        | P::Notifications => None,
    }
}

/// Tell the simulator `udid` to `action` `permission` for `bundle_id`.
pub(crate) async fn set(
    client: &SimctlClient,
    udid: &str,
    bundle_id: &str,
    permission: Permission,
    action: PermissionAction,
) -> Result<(), DeviceControlError> {
    let Some(simctl_perm) = permission.to_simctl() else {
        // Android-only permission on iOS → no-op by design (a
        // cross-platform yaml's `Storage` should not crash an iOS
        // run) — but SAY so: this used to skip in total silence.
        eprintln!(
            "setPermissions: {permission:?} has no iOS mapping — skipped ({action:?} not applied)"
        );
        return Ok(());
    };
    if let Some(why) = not_settable_on_a_simulator(permission) {
        return Err(DeviceControlError::NotForThisKind { why });
    }
    let done = match action {
        PermissionAction::Grant => client.grant_permission(udid, simctl_perm, bundle_id).await,
        PermissionAction::Revoke => client.revoke_permission(udid, simctl_perm, bundle_id).await,
        PermissionAction::Reset => client.reset_permission(udid, simctl_perm, bundle_id).await,
    };
    done.map_err(|e| refusal_in_plain_words(simctl_perm, e))
}

/// Notifications are not a TCC service: iOS keeps their authorization in
/// SpringBoard's bulletin board, which `simctl privacy` cannot write on
/// iOS 27 simulators ("Failed to create TCC authorization record /
/// Operation not permitted") whether granting, revoking or resetting.
/// Writing that store directly takes a SpringBoard restart, which ends the
/// app and runner under test, so the prompt is answered instead.
pub(crate) fn refusal_in_plain_words(
    permission: SimctlPermission,
    e: DeviceControlError,
) -> DeviceControlError {
    let said = e.to_string();
    if !(permission == SimctlPermission::Notifications && said.contains("Operation not permitted"))
    {
        return e;
    }
    DeviceControlError::non_zero_exit(
        "privacy notifications",
        1,
        format!(
            "setPermissions cannot set notifications on this simulator: `simctl privacy` \
             refuses it (Operation not permitted), because notification authorization is \
             not kept where simctl writes. Let the app ask, then answer the prompt with \
             `- tapOn: \"Allow\"` (or \"Don't Allow\"); tapOn presses a button on a system \
             popup when the app has none by that name. Between runs, with no runner up, \
             `smix sim permission --device <device> --app <app> notifications allow` sets it without a \
             prompt.\nsimctl said: {said}"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // simctl's words on sim-smix-02, iOS 27, 2026-11-01
    const REFUSED: &str = "An error was encountered processing the command \
        (domain=NSPOSIXErrorDomain, code=1):\nSimulator device failed to complete the \
        requested operation.\nOperation not permitted\nUnderlying error \
        (domain=NSPOSIXErrorDomain, code=1):\n\tFailed to create TCC authorization record\n\t\
        Operation not permitted";

    #[test]
    fn a_refused_notification_grant_says_what_to_do_instead() {
        let e = DeviceControlError::non_zero_exit("privacy", 1, REFUSED);
        let said = refusal_in_plain_words(SimctlPermission::Notifications, e).to_string();
        assert!(said.contains("tapOn: \"Allow\""), "{said}");
        assert!(
            said.contains("Failed to create TCC authorization record"),
            "{said}"
        );
    }

    #[test]
    fn other_refusals_are_passed_through_untouched() {
        let e = DeviceControlError::non_zero_exit("privacy", 1, REFUSED);
        let before = e.to_string();
        assert_eq!(
            refusal_in_plain_words(SimctlPermission::Photos, e).to_string(),
            before
        );
        let other = DeviceControlError::non_zero_exit("privacy", 1, "Invalid device");
        let before = other.to_string();
        assert_eq!(
            refusal_in_plain_words(SimctlPermission::Notifications, other).to_string(),
            before
        );
    }
}
