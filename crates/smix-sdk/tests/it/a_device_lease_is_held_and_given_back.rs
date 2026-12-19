//! `App` takes a device's lease before it drives it and gives it back
//! when it is done. Both halves are checked against a real ledger in a
//! temp directory: a session that is still alive keeps the device, and a
//! release drops what this process started.

use smix_lease::store::{self, LeaseDir};
use smix_lease::{CleanupAction, CleanupExecutor, CleanupReport, Lease, Resource, Row};
use smix_sdk::leased::AdmissionError;
use smix_sdk::{App, HttpRunnerClient, SimctlClient, SimctlDriver};

/// Admission must not close anything in these cases.
struct NothingToClose;

impl CleanupExecutor for NothingToClose {
    fn execute(&self, _: &str, actions: &[CleanupAction]) -> Vec<CleanupReport> {
        panic!("asked to close {actions:?}");
    }
}

fn app() -> App {
    // nothing listens here; these tests never reach the runner
    let runner = HttpRunnerClient::with_base("http://127.0.0.1:9".to_string());
    App::new(SimctlDriver::new(runner), SimctlClient::new())
}

fn runner_row() -> Resource {
    Resource::Runner {
        port: 22087,
        bundle: None,
        log: None,
        proc: store::identify_self(),
    }
}

#[test]
fn a_device_another_live_session_holds_is_refused() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let dir = LeaseDir::at(tmp.path());
    // pid 1 is always alive and is not this process
    let holder = smix_lease::holder::identify_checked(1)
        .expect("the process table answers")
        .expect("pid 1 is always there");
    store::write(
        &dir,
        &Lease {
            device_id: "UDID-BUSY".into(),
            holder,
            acquired_at: store::now_rfc3339(),
            heartbeat_at: store::now_rfc3339(),
            resources: vec![Row::Known(runner_row())],
        },
    )
    .expect("seed");

    let mut app = app();
    match app.hold_device_lease(&dir, "UDID-BUSY", &NothingToClose) {
        Err(AdmissionError::InUse { holder_pid, .. }) => assert_eq!(holder_pid, 1),
        other => panic!("expected InUse, got {:?}", other.err()),
    }
    assert!(!app.holds_device_lease(), "a refused lease is not held");
}

#[test]
fn giving_the_lease_back_drops_what_this_process_started() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let dir = LeaseDir::at(tmp.path());
    let mut app = app();
    app.hold_device_lease(&dir, "UDID-MINE", &NothingToClose)
        .expect("a free device is granted");
    store::add_resource(&dir, "UDID-MINE", runner_row()).expect("runner row");

    app.release_device_lease().expect("released");

    assert!(!app.holds_device_lease());
    let left = store::read(&dir, "UDID-MINE").expect("read");
    assert!(
        left.as_ref().is_none_or(|l| l
            .known_resources()
            .all(|r| !matches!(r, Resource::Runner { .. }))),
        "the runner row outlived the release: {left:?}"
    );
}
