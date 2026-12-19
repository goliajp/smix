//! Who holds the device after a supervisor restarted its runner.

use super::*;
use crate::runner_rows::record_this_supervisor;
use std::io::Write;

/// A simulator with a recorded runner and no supervisor, held by `holder`.
fn held_by(holder: &ProcIdentity, claimed: bool) -> Machine {
    let mut m = Machine::hard(None);
    if claimed {
        store::record_claim(&m.leases, SIMULATOR, "somebody else booted it").expect("claim it");
    }
    store::set_holder(&m.leases, SIMULATOR, holder.clone()).expect("its holder");
    m.holder = holder.clone();
    m
}

// red when the holder is not put back, or a claim is taken for a free device
#[test]
fn a_restart_leaves_the_device_to_the_one_that_held_it() {
    in_a_process_of_its_own(
        "holder::a_restart_leaves_the_device_to_the_one_that_held_it",
        || {
            let run = StandIn::called("smix-run-elsewhere");
            let mut checked = 0;
            for (holder, claimed) in [
                (run.proc.clone(), false),
                (run.proc.clone(), true),
                (ended(), true),
            ] {
                for which in [0, 1] {
                    let m = held_by(&holder, claimed);
                    let (ended, bring_up, _) = m.interrupted(m.lookups()[which], Goes::Well);
                    ended.expect("the runner was restarted");
                    let meanwhile = if claimed {
                        holder.clone()
                    } else {
                        this_process()
                    };
                    assert_eq!(bring_up.holder_meanwhile, Some(meanwhile), "{claimed}");
                    assert_eq!(m.lease().holder, holder, "{claimed}");
                    assert_eq!(m.supervisors(), [this_process()], "{claimed}");
                    assert!(run.runs(), "the run that held the device was ended");
                    store::remove(&m.leases, SIMULATOR).expect("the next case starts afresh");
                    checked += 1;
                }
            }
            assert_eq!(checked, 6);
        },
    );
}

// red when the holder put back is not compared with the lease it is written to
#[test]
fn a_device_taken_during_the_restart_stays_with_the_one_that_took_it() {
    in_a_process_of_its_own(
        "holder::a_device_taken_during_the_restart_stays_with_the_one_that_took_it",
        || {
            let taker = StandIn::called("smix-run-since");
            let m = held_by(&this_process(), false);
            store::set_holder(&m.leases, SIMULATOR, taker.proc.clone()).expect("it is taken");
            record_this_supervisor(&m.leases, SIMULATOR, &ended()).expect("recorded");
            assert_eq!(m.lease().holder, taker.proc);
            assert_eq!(m.supervisors(), [this_process()]);
        },
    );
}

/// Let the next write of the simulator's ledger go through and the one after
/// it fail. The first lands in a pipe, so the read between the two waits
/// until the place of the second is taken and the ledger is a file again.
fn only_one_more_write(leases: &LeaseDir) -> std::thread::JoinHandle<()> {
    let pipe = leases.path().join("pipe");
    let made = Command::new("mkfifo").arg(&pipe).status().expect("mkfifo");
    assert!(made.success(), "{made}");
    let (next, copy) = (next_write(leases), leases.path().join("copy"));
    let ledger = store::lease_path(leases, SIMULATOR).expect("a ledger's name");
    std::os::unix::fs::symlink(&pipe, &next).expect("the next write goes into the pipe");
    std::thread::spawn(move || {
        let written = std::fs::read(&pipe).expect("the first write");
        // opens once the first is in its place and is read
        let mut to_the_reader = std::fs::OpenOptions::new()
            .write(true)
            .open(&pipe)
            .expect("the read between them");
        std::fs::create_dir(&next).expect("the place of the second is taken");
        std::fs::write(&copy, &written).expect("what was written, in a file");
        std::fs::rename(&copy, &ledger).expect("in the place of the pipe");
        to_the_reader
            .write_all(&written)
            .expect("the reader goes on");
    })
}

// red when a supervisor that is recorded is said to be unrecorded
#[test]
fn a_holder_that_cannot_be_put_back_is_not_said_to_be_an_unrecorded_supervisor() {
    in_a_process_of_its_own(
        "holder::a_holder_that_cannot_be_put_back_is_not_said_to_be_an_unrecorded_supervisor",
        || {
            let m = held_by(&this_process(), false);
            let before = ended();
            let first = only_one_more_write(&m.leases);
            let said = record_this_supervisor(&m.leases, SIMULATOR, &before)
                .expect_err("the second write has no place");
            first.join().expect("the first write was read");
            assert_eq!(m.supervisors(), [this_process()]);
            for part in [
                format!("this supervisor (pid {}) is recorded", std::process::id()),
                format!("pid {}, could not be put back", before.pid),
                "the runner is up and nothing watches it".into(),
            ] {
                assert!(said.contains(&part), "{part:?} is missing: {said}");
            }
            assert!(!said.contains("could not be recorded"), "{said}");
        },
    );
}
