//! The rows of `runner cycle` that end in the bring-up of smix-capsule:
//! whose failure it is comes from the step that stopped it. The steps that
//! need a booted simulator or a real build, and `runner supervise`, which
//! has no `--json`, are judged where their error is mapped, variant by
//! variant.

use std::process::Output;

use super::a_runner_failure_says_whose_it_is::{Row, driven, host, run, smix_on};

fn cycle_on_a_port_with_no_runner() -> Output {
    let line = ["runner", "cycle", "--runner-port", "22992", "--json"];
    run(&host("cycle-port-none"), &line)
}

fn nowhere(tag: &str, line: &[&str]) -> Output {
    smix_on(&host(tag), line)
        .env_remove("SMIX_MACHINE_DIR")
        .env_remove("HOME")
        .output()
        .expect("smix runs")
}

fn cycle_with_no_machine_directory() -> Output {
    let line = ["runner", "cycle", "--runner-port", "22993", "--json"];
    nowhere("cycle-nowhere", &line)
}

const ROWS: [Row; 2] = [
    Row {
        origin: "smix-capsule runner/ios_cycle.rs:cycle_with (no record)",
        fails: "the caller names a port no runner is recorded on",
        cause: "flow",
        says: "no runner recorded on port 22992 — cycle only cycles a known runner",
        drive: cycle_on_a_port_with_no_runner,
    },
    Row {
        origin: "smix-capsule runner/ios_cycle.rs:cycle (no ledgers)",
        fails: "neither HOME nor XDG_DATA_HOME says where this machine keeps ledgers",
        cause: "host",
        says: "no machine-level place to keep device ledgers",
        drive: cycle_with_no_machine_directory,
    },
];

#[test]
fn a_runner_cycled_says_whose_failure_it_is() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 2);
}
