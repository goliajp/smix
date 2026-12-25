use super::*;

fn sim() -> DeviceClass {
    DeviceClass { physical: false }
}

fn phone() -> DeviceClass {
    DeviceClass { physical: true }
}

#[test]
fn a_registered_device_is_addressable_whatever_it_is() {
    // Registration is the invitation. Whether the thing may then be
    // *harmed* is a separate question with a separate gate.
    assert!(may_address("panda", Known::Registered(phone())).is_ok());
    assert!(may_address("sim-smix-02", Known::Registered(sim())).is_ok());
}

#[test]
fn an_unregistered_simulator_stays_addressable() {
    // `smix sim boot --device <a udid nobody registered>` is an ordinary thing
    // to do. The charter's protection is aimed at devices somebody
    // carries, not at ones that rebuild in a minute.
    assert!(
        may_address(
            "C0FFEE00-0000-4000-8000-000000000000",
            Known::UnregisteredVirtual
        )
        .is_ok()
    );
}

#[test]
fn a_device_nobody_registered_is_refused() {
    assert!(may_address("D51116A4-B2AD-5432-8A75-6FBB13F17B58", Known::Unknown).is_err());
}

#[test]
fn the_addressability_refusal_asks_for_a_decision_not_a_retry() {
    // An unregistered device is not a typo. Telling someone to check
    // the spelling would send them looking for a mistake they did not
    // make; what is missing is a decision nobody has taken yet, so
    // the message asks for that decision by name.
    let err =
        may_address("R5CT52DF07D", Known::Unknown).expect_err("an unknown device must refuse");
    let msg = err.to_string();
    assert!(msg.contains("R5CT52DF07D"), "got: {msg}");
    assert!(msg.contains("smix sim register"), "got: {msg}");
    for retry_flavoured in ["check the spelling", "try again", "did you mean"] {
        assert!(
            !msg.to_lowercase().contains(retry_flavoured),
            "the refusal must not read as a typo, got: {msg}"
        );
    }
}

#[test]
fn the_refusal_names_the_device_and_the_way_out() {
    // A guard that only says no gets worked around rather than
    // obeyed. Both halves are asserted because either alone is
    // useless: the device name without the remedy leaves someone
    // guessing, the remedy without the name leaves them unsure it
    // applies to what they just ran.
    let msg = DestructiveRefused::on("panda").to_string();
    assert!(msg.contains("panda"), "got: {msg}");
    assert!(
        msg.contains("smix sim allow-destructive --device panda"),
        "got: {msg}"
    );
    assert!(
        msg.contains("smix sim revoke-destructive --device panda"),
        "the refusal should say how to take it back, got: {msg}"
    );
    let owner = msg.find("the person who owns panda to decide");
    let command = msg.find("smix sim allow-destructive");
    assert!(
        owner.is_some() && owner < command,
        "whose decision it is comes before the command, got: {msg}"
    );
    assert!(
        msg.contains("not undoable"),
        "the refusal should say why, got: {msg}"
    );
}

/// An AVD's name was told that an emulator needs no registration, while it
/// was refused for not being registered.
#[test]
fn the_addressability_refusal_says_what_a_name_of_a_virtual_device_needs() {
    let msg = may_address("my-avd", Known::Unknown)
        .expect_err("a name nothing registered must refuse")
        .to_string();
    assert!(!msg.contains("needs no registration"), "got: {msg}");
    for remedy in [
        "smix sim register my-avd --device emulator-<port> --kind emulator --avd my-avd",
        "smix sim register my-avd --device <UDID>",
        "smix sim register <name> --device my-avd --kind physical-ios|physical-android",
    ] {
        assert!(msg.contains(remedy), "no {remedy:?} in: {msg}");
    }
}

/// A name with a space is quoted in the command to copy; a UDID is no AVD.
#[test]
fn the_registration_to_copy_fits_what_was_named() {
    let refusal = |device| {
        may_address(device, Known::Unknown)
            .expect_err("nothing registered it")
            .to_string()
    };
    let name = refusal("iPhone 17 Pro");
    assert!(
        name.contains("smix sim register \"iPhone 17 Pro\" --device <UDID>"),
        "{name}"
    );
    for udid in [
        "D51116A4-B2AD-5432-8A75-6FBB13F17B58",
        "00008150-000A1B2C3D4E5F60",
    ] {
        let said = refusal(udid);
        assert!(!said.contains("AVD"), "{said}");
        assert!(
            said.contains(&format!("--device {udid} --kind physical-ios")),
            "{said}"
        );
    }
}
