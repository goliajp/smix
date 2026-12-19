//! A device given back after its supervisor restarted the runner that was
//! there when it was taken.

use super::*;

const DEVICE: &str = "UDID-RESTARTED";

/// A process that runs as long as this test and is not it.
fn another() -> ProcIdentity {
    smix_lease::holder::identify_checked(1)
        .expect("the process table answers")
        .expect("pid 1 is always there")
}

fn gone(cmd: &str) -> ProcIdentity {
    ProcIdentity {
        pid: 1,
        started_at: "Thu Jan  1 00:00:01 1970".into(),
        cmd: cmd.into(),
    }
}

fn runner(proc: ProcIdentity) -> Resource {
    Resource::Runner {
        port: 22097,
        bundle: None,
        log: None,
        proc,
    }
}

fn forward(proc: ProcIdentity) -> Resource {
    Resource::PortForward {
        local_port: 22097,
        device_port: 22097,
        proc,
    }
}

fn ledger_with(dir: &LeaseDir, rows: &[Resource]) {
    store::record_boot(dir, DEVICE, true).expect("smix booted it");
    for row in rows {
        store::add_resource(dir, DEVICE, row.clone()).expect("seed a row");
    }
    store::set_holder(dir, DEVICE, gone("smix runner up")).expect("its holder");
}

/// What a supervisor's restart does to the ledger of a device somebody holds.
fn restarted(dir: &LeaseDir, rows: &[Resource]) {
    let holder = store::read(dir, DEVICE)
        .expect("read")
        .expect("held")
        .holder;
    store::drop_process_rows(dir, DEVICE).expect("the old rows go");
    for row in rows {
        store::add_resource(dir, DEVICE, row.clone()).expect("a new row");
    }
    store::set_holder(dir, DEVICE, holder).expect("the holder is put back");
}

fn process_rows(dir: &LeaseDir) -> Vec<Resource> {
    let lease = store::read(dir, DEVICE).expect("read").expect("booted");
    lease
        .known_resources()
        .filter(|r| smix_lease::is_process_backed(r))
        .cloned()
        .collect()
}

// red when only the very rows that were inherited are kept
#[test]
fn rows_a_restart_replaced_outlive_the_release_and_the_next_acquire_adopts_them() {
    let mine = store::identify_self;
    let sidecar = Resource::Supervisor { proc: mine() };
    let cases = [
        (
            vec![runner(mine()), sidecar.clone()],
            vec![runner(another()), sidecar],
        ),
        (vec![runner(mine())], vec![runner(another())]),
        (
            vec![forward(mine()), runner(mine())],
            vec![forward(another()), runner(another())],
        ),
    ];
    for (before, after) in &cases {
        let tmp = tempfile::tempdir().expect("tmpdir");
        let dir = LeaseDir::at(tmp.path());
        ledger_with(&dir, before);
        let ex = executor(true);
        let leased = Leased::acquire(&NeverCalled, &dir, DEVICE, &ex).expect("adopted");
        assert_eq!(leased.inherited(), before.as_slice());
        restarted(&dir, after);

        leased.release().expect("release");
        assert_eq!(process_rows(&dir), *after);
        let holder = store::read(&dir, DEVICE).expect("read").expect("kept");
        assert_eq!(holder.holder, gone("smix runner up"), "this process let go");

        let next = Leased::acquire(&NeverCalled, &dir, DEVICE, &ex).expect("adopted again");
        assert_eq!(next.inherited(), after.as_slice());
        assert!(ex.seen.borrow().is_empty(), "closed {:?}", ex.seen.borrow());
    }
}

// red when a release keeps every service whether one was inherited or not
#[test]
fn a_kind_that_was_not_inherited_goes_with_the_release() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let dir = LeaseDir::at(tmp.path());
    let inherited = runner(store::identify_self());
    ledger_with(&dir, std::slice::from_ref(&inherited));
    let ex = executor(true);
    let leased = Leased::acquire(&NeverCalled, &dir, DEVICE, &ex).expect("adopted");
    for own in [
        forward(another()),
        Resource::Supervisor { proc: another() },
        Resource::Recording {
            path: "/tmp/run.mov".into(),
            proc: another(),
        },
    ] {
        leased.record(own).expect("record");
    }
    assert_eq!(process_rows(&dir).len(), 4);

    leased.release().expect("release");
    assert_eq!(process_rows(&dir), [inherited]);
}

// red when a release puts its own holder over one that took the device since
#[test]
fn a_device_somebody_else_holds_by_now_stays_theirs() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let dir = LeaseDir::at(tmp.path());
    ledger_with(&dir, &[runner(store::identify_self())]);
    let ex = executor(true);
    let leased = Leased::acquire(&NeverCalled, &dir, DEVICE, &ex).expect("adopted");
    store::set_holder(&dir, DEVICE, another()).expect("somebody took it");

    leased.release().expect("release");
    let lease = store::read(&dir, DEVICE).expect("read").expect("kept");
    assert_eq!(lease.holder, another());
}
