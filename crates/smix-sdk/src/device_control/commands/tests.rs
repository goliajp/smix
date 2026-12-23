use super::*;
use std::collections::BTreeSet;

/// The cells of one row as words, in [`DeviceKind::ALL`] order.
fn shape(row: &[Availability; 4]) -> Vec<&'static str> {
    row.iter()
        .map(|cell| match cell {
            Availability::Works => "works",
            Availability::RefusedByName { .. } => "refuses",
        })
        .collect()
}

fn refusals(table: &[(&'static str, [Availability; 4])]) -> Vec<(String, Availability)> {
    let mut found = Vec::new();
    for (name, row) in table {
        for (kind, cell) in DeviceKind::ALL.iter().zip(row) {
            if let Availability::RefusedByName { .. } = cell {
                found.push((format!("{name} on {kind:?}"), *cell));
            }
        }
    }
    found
}

#[test]
fn the_command_rows_are_these_and_each_answers_for_every_kind_of_device() {
    let names: Vec<_> = COMMAND_PLATFORMS.iter().map(|(name, _)| *name).collect();
    assert_eq!(names.len(), 17, "COMMAND_PLATFORMS rows: {names:?}");
    // the order the cells are read in, so the shapes below are about kinds
    assert_eq!(
        DeviceKind::ALL,
        [
            DeviceKind::Simulator,
            DeviceKind::Emulator,
            DeviceKind::PhysicalIos,
            DeviceKind::PhysicalAndroid
        ]
    );
    let on_ios_only = ["works", "refuses", "refuses", "refuses"];
    let on_an_emulator_only = ["refuses", "works", "refuses", "refuses"];
    let on_android = ["refuses", "works", "refuses", "works"];
    let on_virtual_devices = ["works", "works", "refuses", "refuses"];
    for (name, row) in COMMAND_PLATFORMS {
        let wanted = match *name {
            "erase" | "repair_posterboard" | "set_posture" | "hardware_keyboard" | "exec" => {
                on_ios_only
            }
            "navigation" | "split_screen" => on_an_emulator_only,
            "app_log" => on_android,
            _ => on_virtual_devices,
        };
        assert_eq!(shape(row), wanted, "{name}");
        for (cell, kind) in row.iter().zip(DeviceKind::ALL) {
            assert_eq!(command_availability(name, kind), Some(*cell), "{name}");
        }
    }
    for kind in DeviceKind::ALL {
        assert_eq!(command_availability("no-such-command", kind), None);
    }
}

#[test]
fn each_refusal_of_a_command_says_why_and_where_to_go() {
    let refused = refusals(COMMAND_PLATFORMS);
    for (at, cell) in &refused {
        let Availability::RefusedByName { why, instead, .. } = cell else {
            unreachable!("only refusals were taken");
        };
        assert!(!why.trim().is_empty(), "{at} says no why");
        assert!(!instead.trim().is_empty(), "{at} says no way on");
    }
    assert_eq!(refused.len(), 41, "refused cells");
}

#[test]
fn a_phone_and_a_simulator_are_refused_a_log_for_different_reasons() {
    let why = |kind| match command_availability("app_log", kind) {
        Some(Availability::RefusedByName { why, .. }) => why,
        cell => panic!("app_log on {kind:?} is not a refusal: {cell:?}"),
    };
    assert_ne!(why(DeviceKind::Simulator), why(DeviceKind::PhysicalIos));
}

/// Where a rule may stand. Exhaustive: a new rule says so here.
fn stands_in_these_two_tables(rule: RefusalRule) -> bool {
    match rule {
        RefusalRule::OwnerDeviceState
        | RefusalRule::OwnerDevicePower
        | RefusalRule::OwnerDeviceData
        | RefusalRule::NoDeviceTool
        | RefusalRule::NoSuchConcept
        | RefusalRule::NotWiredYet
        | RefusalRule::UnverifiedOnDevice
        | RefusalRule::RealPushServiceOnly
        | RefusalRule::HostSharedNetwork
        | RefusalRule::SimulatorNeverSleeps
        | RefusalRule::SimctlOnly => true,
        // the opt-in's own commands, which write a book and touch no device
        RefusalRule::PhysicalOnlyConsent => false,
        // the runner commands' table
        RefusalRule::AnotherCommandDoesIt => false,
        // the driving verbs' table
        RefusalRule::UnsupportedOnPlatform => false,
    }
}

#[test]
fn the_two_tables_use_every_rule_that_is_theirs_and_no_other() {
    let used: BTreeSet<_> = [ACTION_PLATFORMS, COMMAND_PLATFORMS]
        .iter()
        .flat_map(|table| refusals(table))
        .filter_map(|(_, cell)| match cell {
            Availability::RefusedByName { rule, .. } => Some(rule),
            Availability::Works => None,
        })
        .collect();
    let theirs: BTreeSet<_> = RefusalRule::ALL
        .iter()
        .copied()
        .filter(|rule| stands_in_these_two_tables(*rule))
        .collect();
    assert_eq!(used, theirs);
    assert_eq!((RefusalRule::ALL.len(), theirs.len()), (14, 11));
}

#[test]
fn every_rule_has_a_name_of_its_own() {
    let names: BTreeSet<_> = RefusalRule::ALL.iter().map(|rule| rule.name()).collect();
    assert_eq!(names.len(), RefusalRule::ALL.len());
}
