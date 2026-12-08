use super::*;

fn sim() -> DeviceClass {
    DeviceClass {
        physical: false,
        destructive_opt_in: false,
    }
}

fn phone(opted_in: bool) -> DeviceClass {
    DeviceClass {
        physical: true,
        destructive_opt_in: opted_in,
    }
}

#[test]
fn a_simulator_is_never_gated() {
    // Gating it would add a step to the common case and buy nothing:
    // a simulator can be erased and rebuilt in a minute.
    assert!(may_destroy("sim-smix-02", sim()).is_ok());
}

#[test]
fn a_phone_without_opt_in_is_refused() {
    assert!(may_destroy("panda", phone(false)).is_err());
}

#[test]
fn a_phone_with_opt_in_is_allowed() {
    assert!(may_destroy("panda", phone(true)).is_ok());
}

#[test]
fn a_registered_device_is_addressable_whatever_it_is() {
    // Registration is the invitation. Whether the thing may then be
    // *harmed* is a separate question with a separate gate.
    assert!(may_address("panda", Known::Registered(phone(false))).is_ok());
    assert!(may_address("panda", Known::Registered(phone(true))).is_ok());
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
    let err = may_destroy("panda", phone(false)).expect_err("must refuse");
    let msg = err.to_string();
    assert!(msg.contains("panda"), "got: {msg}");
    assert!(
        msg.contains("smix sim allow-destructive --device panda"),
        "got: {msg}"
    );
    assert!(
        msg.contains("not undoable"),
        "the refusal should say why, got: {msg}"
    );
}
