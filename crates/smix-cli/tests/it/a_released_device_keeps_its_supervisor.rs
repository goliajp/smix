//! A device given back while its supervisor runs and its runner has ended:
//! `smix runner down` still ends that supervisor. The machine directory is
//! the test's own, the supervisor a script it starts, the port one the
//! system gave it.

use super::a_scope_is_taken_in_turn::{smix, text};
use super::a_simulator_change_is_read_back::SIMULATOR;
use super::host_state_is_read_back::{a_process_that_has_ended, a_workspace};
use super::runner_down_two_live_rows::{StandIn, leases, registered, rows_of, runner_on};
use smix_lease::{Resource, store};

// red when the release drops the runner's row and leaves the supervisor's,
// which `runner down` finds only beside it
#[test]
fn a_supervisor_whose_runner_ended_is_ended_by_a_runner_down_after_a_release() {
    let (m, port) = a_workspace("released-supervisor");
    registered(&m);
    let supervisor = StandIn::called("smix-runner-supervise", &m);
    runner_on(&m, SIMULATOR, port.port(), &a_process_that_has_ended());
    let row = Resource::Supervisor {
        proc: supervisor.proc.clone(),
    };
    store::add_resource(&leases(&m), SIMULATOR, row).expect("record the supervisor");
    store::set_holder(&leases(&m), SIMULATOR, a_process_that_has_ended()).expect("its holder");
    let there: Vec<Resource> = store::read(&leases(&m), SIMULATOR)
        .expect("read")
        .expect("seeded")
        .known_resources()
        .cloned()
        .collect();
    assert_eq!(there.len(), 2);

    store::drop_process_rows_except(&leases(&m), SIMULATOR, &there).expect("release");
    assert!(supervisor.runs(), "a release ends nothing");

    let out = smix(&m, &["runner", "down", "--device", SIMULATOR])
        .env("HOME", &*m)
        .env_remove("SMIX_RUNNER_PORT")
        .current_dir(&*m)
        .output()
        .expect("smix runs");
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(!supervisor.runs(), "{said}");
    assert_eq!(rows_of(&m, SIMULATOR), 0, "{said}");
}
