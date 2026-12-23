use super::*;

#[test]
fn a_free_device_is_granted_without_cleaning_anything() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let ex = executor(true);
    let leased = Leased::acquire(&NeverCalled, &LeaseDir::at(tmp.path()), "UDID-FREE", &ex)
        .expect("granted");
    assert!(leased.settled().is_empty());
    assert!(
        ex.seen.borrow().is_empty(),
        "nothing to clean, nothing done"
    );
}

#[test]
fn a_live_holder_refuses_and_names_itself() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let mut lease = live_lease("UDID-BUSY");
    // A different pid than ours, alive: this process's parent shell
    // would do, but pid 1 is guaranteed present and is not us.
    lease.holder = smix_lease::holder::identify_checked(1)
        .expect("the process table answers")
        .expect("pid 1 is always there");
    store::write(&LeaseDir::at(tmp.path()), &lease).expect("write");
    let ex = executor(true);
    match Leased::acquire(&NeverCalled, &LeaseDir::at(tmp.path()), "UDID-BUSY", &ex) {
        Err(AdmissionError::InUse { holder_pid, .. }) => assert_eq!(holder_pid, 1),
        other => panic!("expected InUse, got {other:?}", other = other.err()),
    }
    assert!(
        ex.seen.borrow().is_empty(),
        "a live session must never be cleaned up"
    );
}

#[test]
fn a_refusal_says_how_long_the_holder_has_been_quiet() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let mut lease = live_lease("UDID-QUIET");
    lease.holder = smix_lease::holder::identify_checked(1)
        .expect("the process table answers")
        .expect("pid 1 is always there");
    lease.heartbeat_at = (chrono::Utc::now() - chrono::Duration::minutes(14 * 60 + 3)).to_rfc3339();
    store::write(&LeaseDir::at(tmp.path()), &lease).expect("write");
    let e = Leased::acquire(
        &NeverCalled,
        &LeaseDir::at(tmp.path()),
        "UDID-QUIET",
        &executor(true),
    )
    .err()
    .expect("refused");
    let AdmissionError::InUse { idle_secs, .. } = &e else {
        panic!("expected InUse, got {e:?}")
    };
    assert!(
        idle_secs.is_some_and(|s| s >= (14 * 60 + 3) * 60),
        "{idle_secs:?}"
    );
    assert!(
        e.to_string().contains("ledger last written 14h 3m ago"),
        "{e}"
    );
    assert!(
        !e.to_string().contains("smix_release"),
        "not an MCP holder: {e}"
    );
}

#[test]
fn a_refused_mcp_holder_comes_with_how_it_lets_go() {
    let e = AdmissionError::InUse {
        device_id: "UDID".into(),
        holder_pid: 73,
        holder_cmd: "/usr/local/bin/smix-mcp".into(),
        acquired_at: "2026-11-11T11:26:59Z".into(),
        idle_secs: None,
    };
    let text = e.to_string();
    assert!(
        text.contains("SMIX_MCP_IDLE_RELEASE") && text.contains("smix_release"),
        "{text}"
    );
    assert!(!text.contains("last written"), "{text}");
}

#[test]
fn an_abandoned_device_is_settled_before_it_is_handed_over() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    store::write(&LeaseDir::at(tmp.path()), &dead_holder_lease("UDID-DEAD")).expect("write");
    let ex = executor(true);
    let leased = Leased::acquire(&NeverCalled, &LeaseDir::at(tmp.path()), "UDID-DEAD", &ex)
        .expect("granted");
    assert_eq!(
        ex.seen.borrow().len(),
        2,
        "the dead runner and the boot it performed were both owed"
    );
    assert_eq!(leased.settled().len(), 2, "and the caller is told about it");
    assert!(
        store::read(&LeaseDir::at(tmp.path()), "UDID-DEAD")
            .expect("read")
            .is_none(),
        "the dead holder's ledger is gone once settled"
    );
}

#[test]
fn a_settle_that_failed_does_not_hand_the_device_over() {
    // Handing it over anyway would give the next holder a device with
    // someone else's runner still on it, and no way to know.
    let tmp = tempfile::tempdir().expect("tmpdir");
    store::write(&LeaseDir::at(tmp.path()), &dead_holder_lease("UDID-STUCK")).expect("write");
    let ex = executor(false);
    match Leased::acquire(&NeverCalled, &LeaseDir::at(tmp.path()), "UDID-STUCK", &ex) {
        Err(AdmissionError::NotSettled { details, .. }) => assert!(details.contains("handled")),
        other => panic!("expected NotSettled, got {other:?}", other = other.err()),
    }
    assert!(
        store::read(&LeaseDir::at(tmp.path()), "UDID-STUCK")
            .expect("read")
            .is_some(),
        "the ledger stays so the next command still sees what did not close"
    );
}

#[test]
fn releasing_drops_what_the_lease_covered() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let ex = executor(true);
    let leased =
        Leased::acquire(&NeverCalled, &LeaseDir::at(tmp.path()), "UDID-REL", &ex).expect("granted");
    leased
        .record(Resource::Recording {
            path: "x.mov".into(),
            proc: store::identify_self(),
        })
        .expect("record");
    assert!(
        store::read(&LeaseDir::at(tmp.path()), "UDID-REL")
            .expect("read")
            .is_some()
    );
    leased.release().expect("release");
    assert!(
        store::read(&LeaseDir::at(tmp.path()), "UDID-REL")
            .expect("read")
            .is_none(),
        "nothing was left that this process owes a teardown"
    );
}

#[test]
fn releasing_keeps_the_right_to_shut_down_a_device_we_booted() {
    // The boot outlives the lease. Dropping it here would leave a
    // device smix turned on with nobody entitled to turn it off.
    let tmp = tempfile::tempdir().expect("tmpdir");
    let ex = executor(true);
    let leased = Leased::acquire(&NeverCalled, &LeaseDir::at(tmp.path()), "UDID-BOOT", &ex)
        .expect("granted");
    leased
        .record(Resource::Booted { by_us: true })
        .expect("boot row");
    leased
        .record(Resource::Recording {
            path: "x.mov".into(),
            proc: store::identify_self(),
        })
        .expect("recording row");
    leased.release().expect("release");
    let after = store::read(&LeaseDir::at(tmp.path()), "UDID-BOOT")
        .expect("read")
        .expect("ledger kept");
    assert_eq!(
        after.resources,
        vec![smix_lease::Row::Known(Resource::Booted { by_us: true })]
    );
}

#[tokio::test]
async fn a_started_recording_is_written_into_the_ledger() {
    // Without the row, the only record of a running recording is a
    // struct inside this process — and the mp4 it is writing needs a
    // SIGINT from somebody who knows it exists.
    let tmp = tempfile::tempdir().expect("tmpdir");
    let dev = Recorder::new();
    let ex = executor(true);
    let leased =
        Leased::acquire(&dev, &LeaseDir::at(tmp.path()), "UDID-REC", &ex).expect("granted");
    leased
        .start_recording(Path::new("/tmp/run.mov"))
        .await
        .expect("start");

    let lease = store::read(&LeaseDir::at(tmp.path()), "UDID-REC")
        .expect("read")
        .expect("ledger");
    match lease.known_resources().collect::<Vec<_>>().as_slice() {
        [Resource::Recording { path, proc }] => {
            assert_eq!(path, "/tmp/run.mov", "the row must say where it is writing");
            assert!(
                !proc.started_at.is_empty(),
                "no start time means nothing can verify this pid later"
            );
        }
        other => panic!("expected one recording row, got {other:?}"),
    }
}

#[test]
fn adoption_inherits_rows_and_release_keeps_them() {
    // The lease a dead `runner up` leaves behind: a live runner row
    // under a dead holder. Adoption must (a) succeed, (b) record the
    // row as inherited, and (c) leave it in the ledger on release —
    // dropping it is how the ledger forgot a forwarder that was
    // alive and serving, and a process only the ledger knows about
    // is unfindable the moment the ledger forgets it.
    let tmp = tempfile::tempdir().expect("tmpdir");
    let root = tmp.path();
    let dir = LeaseDir::at(root);
    // A row whose proc is THIS process: certainly alive, so the
    // admission probe sees a live service under a dead holder.
    store::add_resource(
        &dir,
        "UDID-ADOPT",
        smix_lease::Resource::Runner {
            port: 22097,
            bundle: None,
            log: None,
            proc: store::identify_self(),
        },
    )
    .expect("seed runner row");
    store::set_holder(
        &dir,
        "UDID-ADOPT",
        smix_lease::ProcIdentity {
            pid: 1,
            started_at: "Thu Jan  1 00:00:01 1970".into(),
            cmd: "smix runner up (long gone)".into(),
        },
    )
    .expect("dead holder");

    let dev = Recorder::new();
    let ex = executor(true);
    let leased = Leased::acquire(&dev, &dir, "UDID-ADOPT", &ex).expect("adopted, not denied");
    assert_eq!(leased.inherited().len(), 1, "the runner row is inherited");

    leased.release().expect("release");
    let after = store::read(&dir, "UDID-ADOPT")
        .expect("read")
        .expect("the ledger survives release");
    assert!(
        after
            .known_resources()
            .any(|r| matches!(r, smix_lease::Resource::Runner { .. })),
        "release kept the inherited runner row"
    );
}

/// A close that happened may have said what no ledger holds any more.
#[test]
fn a_settle_that_failed_says_also_what_was_closed() {
    struct OneOfTwo;
    impl CleanupExecutor for OneOfTwo {
        fn execute(&self, _: &str, actions: &[CleanupAction]) -> Vec<CleanupReport> {
            assert_eq!(actions.len(), 2);
            vec![
                CleanupReport {
                    line: "a value from before".into(),
                    clean: true,
                },
                CleanupReport {
                    line: "a stop that failed".into(),
                    clean: false,
                },
            ]
        }
    }
    let tmp = tempfile::tempdir().expect("tmpdir");
    let leases = LeaseDir::at(tmp.path());
    store::write(&leases, &dead_holder_lease("UDID-HALF")).expect("write");
    let refused = Leased::acquire(&NeverCalled, &leases, "UDID-HALF", &OneOfTwo)
        .err()
        .expect("refused")
        .to_string();
    for said in ["a value from before", "a stop that failed"] {
        assert!(refused.contains(said), "{refused}");
    }
}
