//! Whose device is this? The question `runner up` and `runner down` did
//! not ask.
//!
//! An Android device has exactly one runner: one instrumentation
//! package, one fixed device-side port, every host port forwarding onto
//! the same in-process server. So neither verb is scoped by port -- and
//! `down` does not even read its `port` argument, it force-stops the
//! package.
//!
//! Measured 2026-08-29: `runner down --device emulator-5554` printed
//! `host ports 60752, 28080 closed`. 60752 was ours; 28080 belonged to a
//! consumer's suite, mid-batch, and its two `smix run` processes went
//! with it. The ledger had recorded whose it was the whole time --
//! `holder.cmd` is the driving process's command line -- and nothing on
//! this path ever read it.
//!
//! This drives the decision against a fabricated ledger, because the
//! only other way to watch it fail is to let a real one through.

use smix_capsule::holder_gate::{DownError, android_gate};
use smix_lease::store::LeaseDir;
use smix_lease::{Lease, ProcIdentity};

fn lease_for(dir: &LeaseDir, serial: &str, holder: ProcIdentity) {
    let now = smix_lease::store::now_rfc3339();
    smix_lease::store::write(
        dir,
        &Lease {
            device_id: serial.to_string(),
            holder,
            acquired_at: now.clone(),
            heartbeat_at: now,
            resources: Vec::new(),
        },
    )
    .expect("write lease");
}

/// A live process that is not this one, identified the way the ledger
/// identifies things.
fn a_live_stranger() -> (std::process::Child, ProcIdentity) {
    let child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn sleep");
    // The start time has to come from the same reader the check uses, or
    // the identity would fail to match for a reason that has nothing to
    // do with what is being tested.
    // read it once it is `sleep`: between fork and exec the child's
    // command line is still this test binary's, and a loaded machine
    // (measured on a 24-core runner) catches it there
    let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(5));
    let identity = loop {
        let look = deadline.look();
        let id = smix_lease::holder::identify_checked(child.id())
            .expect("the table answers")
            .expect("identify the stranger");
        if id.cmd.contains("sleep") || deadline.passed_by(look) {
            break id;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    (child, identity)
}

#[test]
fn a_live_holder_that_is_not_us_stops_the_verb() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let (mut child, stranger) = a_live_stranger();
    lease_for(&leases, "emulator-6554", stranger.clone());

    let refused = android_gate(&leases, "emulator-6554", false, "down");
    let taken = android_gate(&leases, "emulator-6554", true, "down");
    let _ = child.kill();
    let _ = child.wait();
    let Err(DownError::Refused { why: text, .. }) = refused else {
        panic!("expected a refusal for a live holder that is not us, got {refused:?}");
    };
    assert!(text.contains(&format!("pid {}", stranger.pid)), "{text}");
    assert!(
        text.contains("sleep"),
        "the refusal has to carry the holder's command line, or the person \
         reading it cannot tell whose run they were about to end: {text}"
    );
    assert_eq!(taken, Ok(()), "--take-over replaces a holder that was read");
}

#[test]
fn a_holder_that_has_exited_does_not() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let (mut child, stranger) = a_live_stranger();
    let _ = child.kill();
    let _ = child.wait();
    lease_for(&leases, "emulator-6554", stranger);

    // The ordinary case: a flow exits when it is done, and tearing down
    // after one is what every gate does. A check that refused here would
    // refuse the caller its own device, which is worse than the accident
    // it prevents -- it would be hit every run instead of rarely.
    assert!(
        android_gate(&leases, "emulator-6554", false, "down").is_ok(),
        "a holder whose process has ended is not a holder"
    );
}

#[test]
fn our_own_pid_is_not_a_stranger() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    lease_for(&leases, "emulator-6554", smix_lease::store::identify_self());

    assert!(
        android_gate(&leases, "emulator-6554", false, "down").is_ok(),
        "this process holding the device is not a reason to refuse this process"
    );
}

#[test]
fn a_device_with_no_lease_is_free() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    assert!(
        android_gate(&leases, "emulator-9999", false, "up").is_ok(),
        "nothing recorded means nothing to protect"
    );
}

#[test]
fn a_reused_pid_is_not_the_holder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let (mut child, mut stranger) = a_live_stranger();
    // The pid is alive; the process at it is not the one recorded. This
    // is what pid reuse looks like from here, and it is why the ledger
    // records a start time at all -- without comparing it, a device
    // would stay "held" by whatever unrelated process inherited the
    // number, and the refusal would be permanent and about nothing.
    stranger.started_at = "Thu Jan  1 00:00:00 1970".to_string();
    lease_for(&leases, "emulator-6554", stranger);

    assert!(
        android_gate(&leases, "emulator-6554", false, "down").is_ok(),
        "a pid that now belongs to something else is not the recorded holder"
    );

    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn a_ledger_that_cannot_be_read_stops_the_verb_even_with_take_over() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let ledger = dir.path().join("emulator-6554.json");
    std::fs::write(&ledger, "{not json").expect("write");

    for (verb, take_over) in [("up", false), ("up", true), ("down", false), ("down", true)] {
        let gate = android_gate(&leases, "emulator-6554", take_over, verb);
        let Err(DownError::Refused { why: text, .. }) = gate else {
            panic!("expected refusal for `runner {verb}` take_over={take_over}, got {gate:?}");
        };
        for needle in [
            "emulator-6554",
            "smix status --device",
            &format!("cat {}", ledger.display()),
            "--take-over",
        ] {
            assert!(text.contains(needle), "{needle:?} missing from: {text}");
        }
    }
}

fn has_runner_row(dir: &LeaseDir, serial: &str) -> bool {
    smix_lease::store::read(dir, serial)
        .expect("read")
        .is_some_and(|l| {
            l.known_resources()
                .any(|r| matches!(r, smix_lease::Resource::AndroidRunner { .. }))
        })
}

#[test]
fn a_down_that_did_not_finish_keeps_the_runner_row() {
    use smix_capsule::runner_android::{ForwardReceipt, down_verdict, settle_android_rows};
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let serial = "emulator-6554";
    smix_lease::store::add_resource(
        &leases,
        serial,
        smix_lease::Resource::AndroidRunner {
            port: 22093,
            serial: serial.into(),
            proc: smix_lease::store::identify_self(),
            bundle: None,
        },
    )
    .expect("record the runner");
    assert!(
        has_runner_row(&leases, serial),
        "the row is there before down"
    );

    let left_open = ForwardReceipt {
        closed: vec![],
        failed: vec![(
            22093,
            smix_adb::NoAnswer::not_run(
                "adb forward --remove tcp:22093",
                &std::io::Error::other("device offline"),
            ),
        )],
        unread: None,
    };
    let failed = down_verdict(serial, Ok(()), &left_open);
    assert!(matches!(failed, Err(DownError::Failed(_))), "{failed:?}");
    settle_android_rows(&leases, serial, &failed).expect("settle");
    assert!(
        has_runner_row(&leases, serial),
        "a down that left a forward open dropped the runner row"
    );

    let closed = ForwardReceipt {
        closed: vec![22093],
        ..ForwardReceipt::default()
    };
    let done = down_verdict(serial, Ok(()), &closed);
    assert!(done.is_ok(), "{done:?}");
    settle_android_rows(&leases, serial, &done).expect("settle");
    assert!(
        !has_runner_row(&leases, serial),
        "a down that stopped everything kept the runner row"
    );
}
