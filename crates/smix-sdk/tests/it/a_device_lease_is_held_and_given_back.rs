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

// red when a release forgets a runner that was up before the device was taken,
// or leaves this process, which goes on, named as the device's user
#[test]
fn a_runner_that_was_up_before_stays_recorded_also_when_it_was_restarted() {
    let runner_of = |proc| Resource::Runner {
        port: 22097,
        bundle: None,
        log: None,
        proc,
    };
    let tmp = tempfile::tempdir().expect("tmpdir");
    let dir = LeaseDir::at(tmp.path());
    let before = smix_lease::ProcIdentity {
        pid: 1,
        started_at: "Thu Jan  1 00:00:01 1970".into(),
        cmd: "smix runner up (long gone)".into(),
    };
    store::add_resource(&dir, "UDID-UP", runner_of(store::identify_self())).expect("runner row");
    store::set_holder(&dir, "UDID-UP", before.clone()).expect("dead holder");
    let mut app = app();
    app.hold_device_lease(&dir, "UDID-UP", &NothingToClose)
        .expect("adopted");
    let restarted = runner_of(
        smix_lease::holder::identify_checked(1)
            .expect("the process table answers")
            .expect("pid 1 is always there"),
    );
    store::add_resource(&dir, "UDID-UP", restarted.clone()).expect("its row is replaced");

    app.release_device_lease().expect("released");

    let left = store::read(&dir, "UDID-UP")
        .expect("read")
        .expect("the runner is still recorded");
    assert_eq!(left.resources, [Row::Known(restarted)]);
    assert_eq!(left.holder, before);
}

// red when a release leaves the row of a runner that ended while the device
// was held: the next holder is then asked to close it and what smix booted
#[test]
fn a_runner_that_ended_meanwhile_is_not_left_to_the_next_holder() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let dir = LeaseDir::at(tmp.path());
    let mut child = std::process::Command::new("sleep")
        .arg("600")
        .spawn()
        .expect("a stand-in for the runner");
    let up = smix_lease::holder::identify_checked(child.id())
        .expect("the process table answers")
        .expect("it was just started");
    let ended = smix_lease::ProcIdentity {
        pid: 1,
        started_at: "Thu Jan  1 00:00:01 1970".into(),
        cmd: "smix runner up (long gone)".into(),
    };
    let row = Resource::Runner {
        port: 22097,
        bundle: None,
        log: None,
        proc: up,
    };
    store::record_boot(&dir, "UDID-ENDED", true).expect("smix booted it");
    store::add_resource(&dir, "UDID-ENDED", row).expect("runner row");
    store::set_holder(&dir, "UDID-ENDED", ended.clone()).expect("dead holder");
    let mut app = app();
    app.hold_device_lease(&dir, "UDID-ENDED", &NothingToClose)
        .expect("adopted");
    child.kill().expect("end this test's own child");
    child.wait().expect("reap it");

    app.release_device_lease().expect("released");

    let left = store::read(&dir, "UDID-ENDED")
        .expect("read")
        .expect("smix booted it");
    assert_eq!(
        left.resources,
        [Row::Known(Resource::Booted { by_us: true })]
    );
    assert_eq!(left.holder, ended, "this process let go");
    app.hold_device_lease(&dir, "UDID-ENDED", &NothingToClose)
        .expect("free, with nothing to close");
}
