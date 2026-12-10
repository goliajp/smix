use super::*;

fn live(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(s, a)| ((*s).to_string(), (*a).to_string()))
        .collect()
}

#[test]
fn an_avd_still_in_the_slot_it_was_registered_on_is_addressed_there() {
    let out = emulator_address(
        Some("a-01"),
        "emulator-5554",
        &live(&[("emulator-5554", "a-01")]),
    );
    assert_eq!(
        out,
        EmulatorAddress::At {
            serial: "emulator-5554".into()
        }
    );
}

#[test]
fn an_avd_that_moved_slots_is_followed_not_looked_up_by_slot() {
    // This machine, 2026-09-23: the row says 5554, the AVD is on
    // 5556, and 5554 now hosts somebody else's emulator.
    let out = emulator_address(
        Some("a-01"),
        "emulator-5554",
        &live(&[
            ("emulator-5554", "qip-consumer-36"),
            ("emulator-5556", "a-01"),
        ]),
    );
    assert_eq!(
        out,
        EmulatorAddress::MovedTo {
            serial: "emulator-5556".into(),
            recorded: "emulator-5554".into()
        }
    );
}

#[test]
fn an_avd_that_is_not_running_says_who_holds_the_slot_it_used_to_have() {
    let out = emulator_address(
        Some("a-01"),
        "emulator-5554",
        &live(&[("emulator-5554", "qip-consumer-36")]),
    );
    assert_eq!(
        out,
        EmulatorAddress::NotRunning {
            avd: "a-01".into(),
            slot_now: Some("qip-consumer-36".into())
        }
    );
}

#[test]
fn nothing_running_is_not_running_with_nobody_in_the_slot() {
    let out = emulator_address(Some("a-01"), "emulator-5554", &live(&[]));
    assert_eq!(
        out,
        EmulatorAddress::NotRunning {
            avd: "a-01".into(),
            slot_now: None
        }
    );
}

#[test]
fn a_row_with_no_identity_says_so_whatever_is_in_the_slot() {
    // Both directions: an empty slot does not turn "we do not know
    // which device this is" into "we do". That step is exactly how a
    // slot quietly becomes an identity.
    let expected = EmulatorAddress::NoIdentityRecorded {
        serial: "emulator-5554".into(),
    };
    assert_eq!(
        emulator_address(None, "emulator-5554", &live(&[])),
        expected
    );
    assert_eq!(
        emulator_address(
            None,
            "emulator-5554",
            &live(&[("emulator-5554", "somebody-else")])
        ),
        expected
    );
    // An empty string is an absence that was written down, not a name.
    assert_eq!(
        emulator_address(Some(""), "emulator-5554", &live(&[])),
        expected
    );
}

#[test]
fn avd_names_are_matched_byte_for_byte() {
    // `adb` and `emulator -avd` both match verbatim, so a case fold
    // here would address a device neither of them would.
    let out = emulator_address(
        Some("A-01"),
        "emulator-5554",
        &live(&[("emulator-5554", "a-01")]),
    );
    assert_eq!(
        out,
        EmulatorAddress::NotRunning {
            avd: "A-01".into(),
            slot_now: Some("a-01".into())
        }
    );
}

#[test]
fn there_are_five_answers_and_each_carries_a_different_sentence() {
    // A count, not a walk: folding one answer into another is how a
    // refusal turns into a different refusal's wording and stops
    // being about what happened.
    assert_eq!(EmulatorAddress::VARIANTS, 5);
}
