//! Every command says whether it can still be reaching a phone after the
//! question whether the phone is registered was answered.
//!
//! A registration can be removed while a command runs. One that goes on has
//! to ask again, and a new command stands in none of these lists until
//! somebody decided which it is.

use super::one_name_per_meaning::leaves;
use std::collections::BTreeSet;

/// Runs until it is ended or its work is done, and asks again meanwhile; see
/// `a_phone_unregistered_while_a_command_runs`,
/// `a_command_of_several_steps_stops_at_the_refusal` and, for `runner up`,
/// smix-capsule's `a_bring_up_on_a_phone_that_is_taken_away_stops`.
const ASKS_WHILE_IT_RUNS: [&str; 6] = [
    "run",
    "runner cycle",
    "runner forward",
    "runner supervise",
    "runner up",
    "sim log",
];

/// Waits or repeats through the runner's client, which asks before every
/// request.
const ASKS_BEFORE_EACH_REQUEST: [&str; 7] = [
    "authoring capture-taps",
    "authoring sample-tree",
    "fill",
    "find",
    "long-press",
    "tap",
    "wait-for",
];

/// Ends after a few steps, or reaches no phone. Every process it starts
/// against a phone is asked about first, see `smix_lease::reach`.
const OVER_AFTER_ONE_QUESTION: [&str; 88] = [
    "annotate",
    "authoring capture-tree",
    "authoring diff-tree",
    "authoring generate",
    "authoring propose",
    "authoring suggest",
    "bench",
    "capsule down",
    "capsule up",
    "cleanup",
    "clear",
    "describe",
    "diagnostic dump",
    "diagnostic store",
    "doctor",
    "down",
    "drag",
    "guard lifecycle",
    "hide-keyboard",
    "hover",
    "lease acquire",
    "lease claim",
    "lease clear",
    "lease history",
    "lease migrate",
    "lease prune",
    "lease reconcile",
    "lease release",
    "lease renew",
    "lease scope",
    "lease status",
    "migrate",
    "pinch",
    "press-key",
    "record start",
    "record status",
    "record stop",
    "rotate-crown",
    "runner down",
    "runner install",
    "runner uninstall",
    "scroll",
    "sim accessibility",
    "sim allow-destructive",
    "sim boot",
    "sim budget",
    "sim clear-data",
    "sim crashes",
    "sim create",
    "sim delete",
    "sim erase",
    "sim exec",
    "sim frontmost",
    "sim install",
    "sim keyboard",
    "sim keychain-reset",
    "sim launch",
    "sim list",
    "sim locale",
    "sim lock",
    "sim navigation",
    "sim notification list",
    "sim notification tap",
    "sim openurl",
    "sim orientation",
    "sim permission",
    "sim posture",
    "sim push",
    "sim register",
    "sim repair",
    "sim resolve",
    "sim reverse",
    "sim revoke-destructive",
    "sim screenshot",
    "sim settings",
    "sim shutdown",
    "sim split",
    "sim stay-awake",
    "sim terminate",
    "sim uninstall",
    "sim unregister",
    "sim wake",
    "status",
    "swipe",
    "system-popup-action",
    "system-popups",
    "tree",
    "window-size",
];

#[test]
fn every_command_is_in_one_of_the_lists() {
    let real: BTreeSet<String> = leaves().into_iter().map(|(p, _)| p.join(" ")).collect();
    let listed: Vec<String> = ASKS_WHILE_IT_RUNS
        .iter()
        .chain(&ASKS_BEFORE_EACH_REQUEST)
        .chain(&OVER_AFTER_ONE_QUESTION)
        .map(|s| s.to_string())
        .collect();
    let set: BTreeSet<String> = listed.iter().cloned().collect();
    assert_eq!(set.len(), listed.len(), "a command is listed twice");
    let unlisted: Vec<&String> = real.difference(&set).collect();
    assert!(
        unlisted.is_empty(),
        "can these reach a phone after its registration was removed? {unlisted:?}"
    );
    let gone: Vec<&String> = set.difference(&real).collect();
    assert!(gone.is_empty(), "no such command: {gone:?}");
}
