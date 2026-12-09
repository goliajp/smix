use super::*;

fn row(kind: DeviceKind, device_type: &str, avd_name: Option<&str>) -> RegisteredSim {
    RegisteredSim {
        device_name: "d".into(),
        kind,
        destructive_opt_in: false,
        udid: "emulator-5554".into(),
        runtime: String::new(),
        device_type: device_type.into(),
        avd_name: avd_name.map(str::to_string),
        locale: None,
        runner_port: None,
        runner_bundle_prefix: None,
    }
}

#[test]
fn the_new_field_is_absent_from_the_wire_until_it_is_set() {
    // An older reader has to keep reading these files.
    let json = serde_json::to_string(&row(DeviceKind::Emulator, "", None)).expect("serialize");
    assert!(!json.contains("avdName"), "got: {json}");
    let json =
        serde_json::to_string(&row(DeviceKind::Emulator, "", Some("a-01"))).expect("serialize");
    assert!(json.contains("\"avdName\":\"a-01\""), "got: {json}");
    let back: RegisteredSim = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back.avd_name(), Some("a-01"));
}

#[test]
fn an_emulator_row_written_before_the_field_existed_keeps_its_identity() {
    // Registration has written the AVD name into `deviceType` since
    // emulators became registrable. Those rows are not identityless;
    // their identity is in a field named after somebody else's idea.
    let sim = row(DeviceKind::Emulator, "sim-smix-android-01", None);
    assert_eq!(sim.avd_name(), Some("sim-smix-android-01"));
}

#[test]
fn a_simulators_device_type_is_not_an_avd_name() {
    // The same field carries Apple's device type for simulators.
    // Reading that as an identity would invent an AVD called
    // `com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro`.
    let sim = row(
        DeviceKind::Simulator,
        "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro",
        None,
    );
    assert_eq!(sim.avd_name(), None);
    let phone = row(DeviceKind::PhysicalAndroid, "SM-S9010", None);
    assert_eq!(phone.avd_name(), None);
}

#[test]
fn the_new_field_wins_when_both_are_there() {
    let sim = row(DeviceKind::Emulator, "old-name", Some("new-name"));
    assert_eq!(sim.avd_name(), Some("new-name"));
}
