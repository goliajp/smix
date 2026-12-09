use super::*;

const UDID: &str = "47ACEAE5-36BA-4C62-811B-F09B397910D7";

#[test]
fn each_virtual_kind_takes_its_own_platforms_identifiers() {
    assert!(identifier_fits(DeviceKind::Simulator, UDID).is_ok());
    assert!(identifier_fits(DeviceKind::Emulator, "emulator-5554").is_ok());
    // And not each other's. A UDID registered as an emulator would
    // be an alias for something adb can never be handed.
    assert!(identifier_fits(DeviceKind::Simulator, "emulator-5554").is_err());
    assert!(identifier_fits(DeviceKind::Emulator, UDID).is_err());
}

#[test]
fn a_physical_identifier_is_taken_as_given() {
    // Nothing on this machine can enumerate the world's phones, so
    // there is no catalogue to check against — which is precisely
    // why registering one is a deliberate act. Both spellings are
    // legitimate: a UDID for iOS, an adb serial for Android.
    assert!(identifier_fits(DeviceKind::PhysicalIos, "00008120-001410C11A42201E").is_ok());
    assert!(identifier_fits(DeviceKind::PhysicalAndroid, "R5CT52DF07D").is_ok());
    // Empty is still nothing.
    assert!(identifier_fits(DeviceKind::PhysicalIos, "   ").is_err());
}

#[test]
fn an_emulator_serial_is_recognised_not_guessed() {
    assert!(is_emulator_serial("emulator-5554"));
    assert!(!is_emulator_serial("emulator-"));
    assert!(!is_emulator_serial("emulator-abcd"));
    // Case matters: adb matches serials verbatim, and this is not a
    // device. The UDID path upper-cases; this one must not.
    assert!(!is_emulator_serial("EMULATOR-5554"));
    assert!(!is_emulator_serial("R5CT52DF07D"));
}

#[test]
fn apple_identifiers_are_normalised_and_adb_serials_are_not() {
    // Measured, not assumed: `devicectl` rejects the lower-case
    // spelling of a UDID it accepts in upper-case, so upper-casing
    // an Apple identifier rescues it. `adb` matches byte for byte,
    // so the same move would break it.
    assert_eq!(
        canonical_identifier(
            DeviceKind::Simulator,
            "47aceae5-36ba-4c62-811b-f09b397910d7"
        ),
        "47ACEAE5-36BA-4C62-811B-F09B397910D7"
    );
    assert_eq!(
        canonical_identifier(DeviceKind::PhysicalIos, "00008120-001410c11a42201e"),
        "00008120-001410C11A42201E"
    );
    assert_eq!(
        canonical_identifier(DeviceKind::Emulator, "emulator-5554"),
        "emulator-5554"
    );
    assert_eq!(
        canonical_identifier(DeviceKind::PhysicalAndroid, "abc123xyz"),
        "abc123xyz"
    );
}

#[test]
fn an_alias_resolves_to_what_was_stored_not_to_an_upper_cased_copy() {
    // The bug this pins: `sim resolve` used to upper-case whatever
    // it returned, so a registered `emulator-5554` came back as
    // `EMULATOR-5554` — a string adb does not answer to. Normalising
    // happens once, at registration, where the kind is known.
    let mut sims = BTreeMap::new();
    sims.insert(
        "emu".to_string(),
        RegisteredSim {
            device_name: "emu".into(),
            udid: "emulator-5554".into(),
            runtime: String::new(),
            device_type: String::new(),
            avd_name: None,
            locale: None,
            runner_port: None,
            runner_bundle_prefix: None,
            kind: DeviceKind::Emulator,
            destructive_opt_in: false,
        },
    );
    let reg = SimRegistry { sims };
    assert_eq!(reg.resolve("emu").unwrap(), "emulator-5554");
}

#[test]
fn the_mismatch_says_what_that_kind_looks_like() {
    // "not UDID-form" told an Android user the shape of a thing they
    // were not registering. The message has to name the world they
    // are actually in.
    let e = identifier_fits(DeviceKind::Emulator, UDID).expect_err("must refuse");
    let msg = e.to_string();
    assert!(msg.contains("emulator-<port>"), "got: {msg}");
    assert!(msg.contains("adb devices"), "got: {msg}");
    assert!(!msg.contains("8-4-4-4-12"), "wrong world named: {msg}");
}

#[test]
fn a_registry_written_before_this_field_reads_as_simulator() {
    // The compatibility case that matters: every existing registry on
    // every machine was written without `kind`. Reading those as
    // physical would put a working simulator setup behind an opt-in
    // its owner never asked for.
    let json = r#"{
            "deviceName": "sim-smix-02",
            "udid": "5D087114-ECB3-443C-8DDB-40EEF9CFB90C",
            "runtime": "iOS-26-5",
            "deviceType": "iPhone-17-Pro"
        }"#;
    let sim: RegisteredSim = serde_json::from_str(json).expect("old record still parses");
    assert_eq!(sim.kind, DeviceKind::Simulator);
    assert!(!sim.kind.is_physical());
    assert!(!sim.destructive_opt_in, "opt-in defaults to off");
}

#[test]
fn every_kind_knows_whether_it_is_physical() {
    assert!(!DeviceKind::Simulator.is_physical());
    assert!(!DeviceKind::Emulator.is_physical());
    assert!(DeviceKind::PhysicalIos.is_physical());
    assert!(DeviceKind::PhysicalAndroid.is_physical());
}

#[test]
fn kind_roundtrips_with_its_wire_spelling_pinned() {
    let sim = RegisteredSim {
        device_name: "panda".into(),
        kind: DeviceKind::PhysicalIos,
        destructive_opt_in: true,
        udid: "00008120-001410C11A42201E".into(),
        runtime: "iOS-26-5".into(),
        device_type: "iPhone15,4".into(),
        avd_name: None,
        locale: None,
        runner_port: None,
        runner_bundle_prefix: None,
    };
    let json = serde_json::to_string(&sim).expect("serialize");
    assert!(json.contains("\"physicalIos\""), "got: {json}");
    assert!(json.contains("\"destructiveOptIn\":true"), "got: {json}");
    let back: RegisteredSim = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back.kind, DeviceKind::PhysicalIos);
    assert!(back.destructive_opt_in);
}
