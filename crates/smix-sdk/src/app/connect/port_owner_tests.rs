use crate::*;
use smix_driver::port_owner::Authority;
use smix_driver::{Platform, bring_up};

/// A port that reaches another device is refused before anything connects:
/// whoever holds the forward decides which device is driven, not the name
/// the command was given.
#[test]
fn a_port_that_reaches_another_device_is_refused() {
    let refused = App::check_port_owner(
        22087,
        Some("emulator-6554"),
        &Authority::Consulted(vec!["emulator-6556".into()]),
        Platform::Android,
    )
    .expect_err("driving emulator-6556 under the name emulator-6554");
    assert_eq!(refused.code, FailureCode::DriverError);
    assert!(
        refused.message.contains("refusing to drive port 22087")
            && refused.message.contains("emulator-6556"),
        "{}",
        refused.message
    );
    let hint = refused.hint.expect("a hint");
    assert!(hint.contains(bring_up::RUNNER_UP_ANDROID), "{hint}");
}

#[test]
fn a_port_that_reaches_the_named_device_is_driven() {
    App::check_port_owner(
        22087,
        Some("emulator-6554"),
        &Authority::Consulted(vec!["emulator-6554".into()]),
        Platform::Android,
    )
    .expect("the port reaches the device the command named");
}
