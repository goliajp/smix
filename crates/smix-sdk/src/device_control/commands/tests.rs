use super::*;

/// The cells of one row as words, in [`DeviceKind::ALL`] order.
fn shape(row: &[Availability; 4]) -> Vec<&'static str> {
    row.iter()
        .map(|cell| match cell {
            Availability::Works => "reads",
            Availability::RefusedByName { .. } => "refuses",
        })
        .collect()
}

#[test]
fn the_one_command_row_is_log_and_answers_for_every_kind_of_device() {
    assert_eq!(
        COMMAND_PLATFORMS.len(),
        1,
        "COMMAND_PLATFORMS rows: {:?}",
        COMMAND_PLATFORMS
            .iter()
            .map(|(n, _)| *n)
            .collect::<Vec<_>>()
    );
    let (name, row) = &COMMAND_PLATFORMS[0];
    assert_eq!(*name, "log");
    // the order the cells are read in, so the shape below is about kinds
    assert_eq!(
        DeviceKind::ALL,
        [
            DeviceKind::Simulator,
            DeviceKind::Emulator,
            DeviceKind::PhysicalIos,
            DeviceKind::PhysicalAndroid
        ]
    );
    assert_eq!(shape(row), ["refuses", "reads", "refuses", "reads"]);
    for (i, kind) in DeviceKind::ALL.iter().enumerate() {
        assert_eq!(command_availability("log", *kind), Some(row[i]), "{kind:?}");
        assert_eq!(command_availability("no-such-command", *kind), None);
    }
}

#[test]
fn each_refusal_of_a_log_says_why_and_where_to_go_and_the_phone_has_its_own_reason() {
    let refusal = |kind| match command_availability("log", kind) {
        Some(Availability::RefusedByName { why, instead }) => (why, instead),
        cell => panic!("log on {kind:?} is not a refusal: {cell:?}"),
    };
    let (simulator_why, simulator_instead) = refusal(DeviceKind::Simulator);
    let (phone_why, phone_instead) = refusal(DeviceKind::PhysicalIos);
    for (what, text) in [
        ("simulator why", simulator_why),
        ("simulator instead", simulator_instead),
        ("phone why", phone_why),
        ("phone instead", phone_instead),
    ] {
        assert!(!text.trim().is_empty(), "{what} is empty");
    }
    assert_ne!(
        simulator_why, phone_why,
        "a physical iPhone and a simulator are refused for different reasons"
    );
}
