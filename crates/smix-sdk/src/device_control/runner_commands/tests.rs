use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn each_runner_command_works_or_says_why_and_where_to_go() {
    let mut refused: BTreeMap<&str, usize> = BTreeMap::new();
    let mut rules = BTreeSet::new();
    for (name, row) in RUNNER_PLATFORMS {
        for (kind, cell) in DeviceKind::ALL.into_iter().zip(row) {
            assert_eq!(runner_availability(name, kind), Some(*cell), "{name}");
            if let Availability::RefusedByName { rule, why, instead } = cell {
                assert!(!why.trim().is_empty(), "{name} on {kind:?} says no why");
                assert!(
                    !instead.trim().is_empty(),
                    "{name} on {kind:?} says no way on"
                );
                *refused.entry(name).or_default() += 1;
                rules.insert(*rule);
            }
        }
    }
    // the refused cells of each row of this table
    assert_eq!(
        refused,
        BTreeMap::from([
            ("runner_cycle", 2),
            ("runner_supervise", 2),
            ("runner_uninstall", 2),
            ("runner_forward", 3),
            ("capsule_up", 3),
            ("capsule_down", 3),
        ])
    );
    assert_eq!(RUNNER_PLATFORMS.len(), 8);
    assert_eq!(
        rules,
        BTreeSet::from([
            RefusalRule::NotWiredYet,
            RefusalRule::HostSharedNetwork,
            RefusalRule::AnotherCommandDoesIt,
            RefusalRule::OwnerDevicePower,
        ])
    );
    assert_eq!(
        runner_availability("runner_install", DeviceKind::Simulator),
        None
    );
}
