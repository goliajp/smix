//! What `sim shutdown` and `sim boot` decide once the wait for an emulator
//! is over, read in this process: the wait on tokio's paused clock, and
//! each refusal against a ledger in a temporary directory and a live
//! process standing in for the emulator. Only the refusal for a device
//! with no ledger is also run through the binary, which waits the real
//! 30 s; the others are read here only.

use super::*;
use smix_lease::store::{self, LeaseDir};
use smix_lease::{Resource, holder};
use std::cell::Cell;
use std::process::{Child, Command};

fn unlisted(pid: u32) -> EmulatorAddress {
    EmulatorAddress::NotAnswering {
        avd: "pixel_avd".into(),
        seen: Unanswering::Unlisted { pid, serial: None },
    }
}

/// `wait_for_return` over a look that reads the emulator back from look
/// `returns` on: what it returned, how many looks, and the time it took.
async fn waited(returns: u32) -> (EmulatorAddress, u32, Duration) {
    let looks = Cell::new(0);
    let began = tokio::time::Instant::now();
    let last = wait_for_return(unlisted(7), || {
        looks.set(looks.get() + 1);
        Ok::<_, String>(if looks.get() >= returns {
            EmulatorAddress::At {
                serial: "emulator-6556".into(),
            }
        } else {
            unlisted(7)
        })
    })
    .await
    .expect("every list was read");
    (last, looks.get(), began.elapsed())
}

#[tokio::test(start_paused = true)]
async fn an_emulator_that_stays_away_is_looked_for_once_a_second_for_return_wait() {
    assert_eq!(RETURN_WAIT, Duration::from_secs(30));
    assert_eq!(waited(u32::MAX).await, (unlisted(7), 30, RETURN_WAIT));
}

#[tokio::test(start_paused = true)]
async fn an_emulator_that_returns_ends_the_wait_at_the_look_that_reads_it() {
    let at = EmulatorAddress::At {
        serial: "emulator-6556".into(),
    };
    assert_eq!(waited(3).await, (at.clone(), 3, Duration::from_secs(3)));
    assert_eq!(waited(1).await, (at, 1, POLL));
}

/// An adb that restarts its server mid-wait gives no list for a moment:
/// the emulator is looked for again, and only a last look that was not read
/// is the wait's answer.
#[tokio::test(start_paused = true)]
async fn a_list_not_read_in_the_wait_is_asked_for_again() {
    let looks = Cell::new(0);
    let found = wait_for_return(unlisted(7), || {
        looks.set(looks.get() + 1);
        match looks.get() {
            1 => Err("no server"),
            _ => Ok(EmulatorAddress::At {
                serial: "emulator-6556".into(),
            }),
        }
    });
    assert!(matches!(found.await, Ok(EmulatorAddress::At { .. })));
    assert_eq!(looks.get(), 2);
    let never = wait_for_return(unlisted(7), || Err("no server")).await;
    assert_eq!(never, Err("no server"));
}

/// A ledger in a temporary directory and live processes this test ends.
struct Here {
    dir: tempfile::TempDir,
    serial: String,
    children: Vec<Child>,
}

impl Drop for Here {
    fn drop(&mut self) {
        for child in &mut self.children {
            // a child that already exited is killed as Ok too
            child.kill().expect("the child is ours");
            child.wait().expect("the child is ours");
        }
    }
}

impl Here {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a temp dir");
        std::fs::create_dir_all(dir.path().join("leases")).expect("the temp dir is writable");
        Self {
            dir,
            serial: "emulator-6556".into(),
            children: Vec::new(),
        }
    }

    fn leases(&self) -> LeaseDir {
        LeaseDir::at(self.dir.path().join("leases"))
    }

    /// A live process, its identity read once its command line is its own:
    /// Linux hands the parent back while the child still shows the parent's.
    fn process(&mut self) -> ProcIdentity {
        let child = Command::new("sleep")
            .arg("300")
            .spawn()
            .expect("sleep runs");
        let pid = child.id();
        // pushed first so that Drop ends it even when the read below panics
        self.children.push(child);
        let until = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let read = holder::identify_checked(pid)
                .expect("the process table answers")
                .expect("the child is running");
            if read.cmd == "sleep 300" {
                return read;
            }
            assert!(std::time::Instant::now() < until, "{read:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The ledger `sim boot` leaves once its own process has exited.
    fn booted_by_smix(&self, started: Option<ProcIdentity>) {
        let dir = self.leases();
        store::record_boot(&dir, &self.serial, true).expect("the ledger is writable");
        store::add_resource(&dir, &self.serial, emulator_row(started))
            .expect("the ledger is writable");
        let mut lease = store::read(&dir, &self.serial)
            .expect("read")
            .expect("a ledger");
        lease.holder.started_at = "previous holder of this pid".into();
        store::write(&dir, &lease).expect("the ledger is writable");
    }

    fn to_end(&self, pid: u32) -> Result<ProcIdentity, CliError> {
        to_end("away", "pixel_avd", pid, &self.serial, &self.leases())
    }
}

fn emulator_row(proc: Option<ProcIdentity>) -> Resource {
    Resource::Emulator {
        avd: "pixel_avd".into(),
        console_log: None,
        proc,
    }
}

/// The whole refusal of `pid`: a host failure whose sentence is what was
/// seen after the wait and then `why`.
fn refused(got: Result<ProcIdentity, CliError>, pid: u32, why: &str) {
    let Err(CliError::Failed { said, failure }) = got else {
        panic!("not a refusal: {got:?}");
    };
    assert_eq!(failure.cause(), Cause::Host, "{said}");
    assert_eq!(
        said,
        format!(
            "away names the AVD `pixel_avd`, whose emulator process is running (pid {pid}) and \
             adb lists no device for it 30s after smix began waiting. {why}"
        )
    );
}

const NO_RECORD: &str = "This machine's ledger has no record that smix started this process, \
                         so nothing was ended: whoever started it stops it.";

#[test]
fn the_process_smix_recorded_starting_is_the_one_ended() {
    let mut here = Here::new();
    let started = here.process();
    here.booted_by_smix(Some(started.clone()));
    assert_eq!(here.to_end(started.pid).expect("ours to end"), started);
}

#[test]
fn a_ledger_without_a_record_of_the_process_ends_nothing() {
    let mut here = Here::new();
    let pid = here.process().pid;
    refused(here.to_end(pid), pid, NO_RECORD);
    // the ledger a smix that kept no process identity wrote
    here.booted_by_smix(None);
    refused(here.to_end(pid), pid, NO_RECORD);
}

#[test]
fn another_live_holder_stops_the_ending() {
    let mut here = Here::new();
    let started = here.process();
    here.booted_by_smix(Some(started.clone()));
    let by = here.process();
    store::set_holder(&here.leases(), &here.serial, by.clone()).expect("writable");
    refused(
        here.to_end(started.pid),
        started.pid,
        &format!(
            "emulator-6556 is held by pid {} (`sleep 300`), which is still alive, so nothing \
             was ended. `smix lease status --device emulator-6556` says what it has open.",
            by.pid
        ),
    );
}

#[test]
fn a_pid_that_is_another_process_than_the_one_recorded_is_not_ended() {
    let mut here = Here::new();
    let mut recorded = here.process();
    recorded.started_at = "Thu Jan  1 00:00:00 2026".into();
    here.booted_by_smix(Some(recorded.clone()));
    let pid = recorded.pid;
    refused(
        here.to_end(pid),
        pid,
        &format!(
            "pid {pid} is not the process smix recorded starting for `pixel_avd` (pid {pid}, \
             started Thu Jan  1 00:00:00 2026), so nothing was ended."
        ),
    );
}

/// adb lists an emulator on the serial again: it is told to quit only when
/// it can be the one smix started and nobody else holds it.
#[test]
fn an_emulator_back_on_adb_is_stopped_only_when_it_can_be_the_recorded_one() {
    let mut here = Here::new();
    let may = |here: &Here| {
        crate::sim_shutdown::may_stop(&here.serial, &here.leases()).map_err(|e| e.to_string())
    };
    // a ledger that kept no process says nothing against it
    here.booted_by_smix(None);
    assert_eq!(may(&here), Ok(()));
    let started = here.process();
    store::drop_resource_kind(&here.leases(), &here.serial, &emulator_row(None)).expect("drop");
    here.booted_by_smix(Some(started.clone()));
    assert_eq!(may(&here), Ok(()));

    let by = here.process();
    store::set_holder(&here.leases(), &here.serial, by.clone()).expect("writable");
    let held = may(&here).expect_err("somebody holds it");
    assert!(held.contains(&format!("held by pid {}", by.pid)), "{held}");

    here.booted_by_smix(Some(started));
    here.children[0].kill().expect("this test's");
    here.children[0].wait().expect("reap");
    let another = may(&here).expect_err("the recorded one has quit");
    assert!(
        another.contains("is another, which was left alone"),
        "{another}"
    );
}
