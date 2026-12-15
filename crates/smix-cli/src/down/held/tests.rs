use super::*;
use smix_capsule::runner_view::{Listener, Session, Survey};
use smix_capsule::shutdown_gate::{StoppedByMe, unrecorded_holder_gate_with};

const X: &str = "0F0F0F0F-DDDD-0000-0000-000000000001";
const Y: &str = "0F0F0F0F-DDDD-0000-0000-000000000002";

/// The runner sessions of a machine where a session started outside smix
/// drives the runner of X, and nothing drives Y.
fn x_is_driven(device: &str) -> HolderVerdict {
    unrecorded_holder_gate_with(device, &StoppedByMe::default(), || Survey {
        listeners: vec![Listener {
            port: 22096,
            device_id: X.into(),
            app_pid: 9096,
            session: Session::Pid(4100),
        }],
        not_asked: Vec::new(),
    })
}

fn held_by_test(_: &str) -> HolderVerdict {
    HolderVerdict::Refuse {
        why: "a session of the test drives it".into(),
    }
}

// red when a runner refusal that names no device does not keep every
// simulator up
#[test]
fn a_refusal_naming_no_device_keeps_every_simulator_up() {
    let mut skip = Skip::default();
    skip.add(&DownError::refused(
        None,
        "the device ledgers could not be read",
    ));
    let free = |_: &str| HolderVerdict::Proceed;
    for id in [X, Y] {
        let why = shutdown_refusal(id, &skip, &free).expect("left running");
        assert!(
            why.contains("the device ledgers could not be read"),
            "{why}"
        );
    }
    assert_eq!(shutdown_refusal("emulator-5554", &skip, &free), None);

    let mut skip = Skip::default();
    skip.add(&DownError::refused(Some(X), "pid 4100 drives it"));
    skip.add(&DownError::Failed("port 22096 still answers".into()));
    assert!(shutdown_refusal(X, &skip, &free).is_some());
    assert_eq!(shutdown_refusal(Y, &skip, &free), None);
}

// red when step 1's shutdown of a ledger's simulator does not ask the
// question after the boot row
#[test]
fn step_one_asks_before_a_ledgers_simulator_is_shut_down() {
    let why = simulator_refusal(|| None, X, &x_is_driven).expect("X is left running");
    assert!(why.contains("session pid 4100"), "{why}");
    assert_eq!(simulator_refusal(|| None, Y, &x_is_driven), None);
    assert_eq!(
        simulator_refusal(|| Some("the boot row changed".into()), X, &held_by_test).as_deref(),
        Some("the boot row changed")
    );
}

// red when step 5's shutdown of a registered simulator does not ask the
// question after the boot row
#[test]
fn step_five_asks_before_a_registered_simulator_is_shut_down() {
    let mut problems = Vec::new();
    assert!(!shutdown_permitted(
        true,
        "x",
        X,
        &Skip::default(),
        &held_by_test,
        &mut problems
    ));
    assert_eq!(problems, ["a session of the test drives it"]);
    let mut problems = Vec::new();
    let free = |_: &str| HolderVerdict::Proceed;
    assert!(shutdown_permitted(
        true,
        "y",
        Y,
        &Skip::default(),
        &free,
        &mut problems
    ));
    assert!(!shutdown_permitted(
        false,
        "y",
        Y,
        &Skip::default(),
        &free,
        &mut problems
    ));
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn step_five_skips_the_device_earlier_teardown_refused() {
    let mut skip = Skip::default();
    skip.add(&DownError::refused(Some(X), "pid 4100 drives it"));
    let mut problems = Vec::new();
    assert!(!shutdown_permitted(
        true,
        "x",
        X,
        &skip,
        &|_| { panic!("did not skip the refused device") },
        &mut problems
    ));
    assert!(shutdown_permitted(
        true,
        "y",
        Y,
        &skip,
        &|_| HolderVerdict::Proceed,
        &mut problems
    ));
    assert!(problems.is_empty(), "{problems:?}");
}
