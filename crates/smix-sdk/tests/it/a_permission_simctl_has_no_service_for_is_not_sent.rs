//! A flow's `setPermissions` on a simulator used to hand bluetooth,
//! health, faceid and homekit to `simctl privacy`, which has no service
//! by those names, and failed with simctl's own words. They are refused
//! by name before anything is spawned, as the flow's own mistake.

use smix_error::Cause;
use smix_sdk::device_control::{DeviceControl, Permission};
use smix_sdk::{IosDeviceControl, PermissionAction, not_settable_on_a_simulator};
use smix_simctl::DeviceControlError;

const UDID: &str = "00000000-0000-4000-8000-0000000000C1";

#[tokio::test]
async fn each_is_refused_by_name_before_simctl_is_asked() {
    let refused: Vec<Permission> = Permission::ALL
        .iter()
        .copied()
        .filter(|&p| not_settable_on_a_simulator(p).is_some())
        .collect();
    let names: Vec<&str> = refused.iter().map(|p| p.name()).collect();
    assert_eq!(names, ["bluetooth", "health", "faceid", "homekit"]);

    let device = IosDeviceControl::new();
    let mut asked = 0;
    for permission in refused {
        for action in [
            PermissionAction::Grant,
            PermissionAction::Revoke,
            PermissionAction::Reset,
        ] {
            let e = device
                .set_permission(UDID, "com.example.app", permission, action)
                .await
                .expect_err("refused");
            let name = permission.name();
            // anything else is a simctl that was spawned, or was looked for
            let DeviceControlError::NotForThisKind { why } = &e else {
                panic!("{name} {action:?} was sent to simctl: {e}");
            };
            assert!(
                why.starts_with(&format!("{name} cannot be set on a simulator")),
                "{why}"
            );
            let failure = smix_sdk::simctl_to_failure(e);
            assert_eq!(failure.cause, Cause::Flow, "{name}: {}", failure.message);
            assert!(failure.message.contains("Nothing was sent"), "{failure:?}");
            asked += 1;
        }
    }
    assert_eq!(asked, 12);
}
