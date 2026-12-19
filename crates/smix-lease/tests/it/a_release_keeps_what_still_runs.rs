//! What a device that is given back still says was there before it was taken:
//! the processes that run, and not one that ended meanwhile.

use smix_lease::store::{self, LeaseDir};
use smix_lease::{Admission, CleanupAction, Lease, ProcIdentity, Resource, Row};

const DEVICE: &str = "00000000-AAAA-BBBB-CCCC-00000000D0A1";
const BOOTED: Resource = Resource::Booted { by_us: true };

/// A process of this test's own that runs until it is ended.
struct StandIn {
    child: std::process::Child,
    proc: ProcIdentity,
}

impl StandIn {
    fn running() -> Self {
        let child = std::process::Command::new("sleep")
            .arg("600")
            .spawn()
            .expect("sleep starts");
        let proc = smix_lease::holder::identify_checked(child.id())
            .expect("the process table answers")
            .expect("it was just started");
        Self { child, proc }
    }

    fn end(&mut self) {
        self.child.kill().expect("end this test's own child");
        self.child.wait().expect("reap it");
    }

    fn ended() -> ProcIdentity {
        let mut stand_in = Self::running();
        stand_in.end();
        stand_in.proc.clone()
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn runner(proc: ProcIdentity) -> Resource {
    Resource::Runner {
        port: 49152,
        bundle: None,
        log: None,
        proc,
    }
}

fn forward(proc: ProcIdentity) -> Resource {
    Resource::PortForward {
        local_port: 49152,
        device_port: 49152,
        proc,
    }
}

fn android_runner(proc: ProcIdentity) -> Resource {
    Resource::AndroidRunner {
        port: 49152,
        serial: "emulator-6554".into(),
        bundle: None,
        proc,
    }
}

/// A ledger holding `rows` whose holder has ended, given back by a command
/// that found `inherited` there.
fn given_back(rows: &[Resource], inherited: &[Resource]) -> (tempfile::TempDir, LeaseDir) {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let dir = LeaseDir::at(tmp.path().join("leases"));
    let lease = Lease {
        device_id: DEVICE.into(),
        holder: StandIn::ended(),
        acquired_at: store::now_rfc3339(),
        heartbeat_at: store::now_rfc3339(),
        resources: rows.iter().cloned().map(Row::Known).collect(),
    };
    store::write(&dir, &lease).expect("seed the ledger");
    store::drop_process_rows_except(&dir, DEVICE, inherited).expect("release");
    (tmp, dir)
}

fn rows(dir: &LeaseDir) -> Vec<Resource> {
    let lease = store::read(dir, DEVICE).expect("read").expect("a ledger");
    lease.known_resources().cloned().collect()
}

fn admission(dir: &LeaseDir) -> Admission {
    smix_lease::assess(&store::collect_facts(dir, DEVICE).expect("the facts"))
}

// red when a release keeps the row of a runner that ended: the next command
// then shuts down the simulator smix booted
#[test]
fn a_runner_that_ended_is_not_left_for_the_next_command_to_clean_up() {
    let ended = runner(StandIn::ended());
    let seeded = [BOOTED, ended.clone()];
    let (_tmp, dir) = given_back(&seeded, std::slice::from_ref(&ended));
    assert_eq!(rows(&dir), [BOOTED]);
    assert_eq!(admission(&dir), Admission::Granted);

    // what the row would have had the next command do
    store::add_resource(&dir, DEVICE, ended).expect("the row is there again");
    store::set_holder(&dir, DEVICE, StandIn::ended()).expect("its holder ended");
    let Admission::Reclaimable { cleanup, .. } = admission(&dir) else {
        panic!("the row asks for no cleanup, so this test shows nothing");
    };
    let shutdown = CleanupAction::ShutdownSim {
        udid: DEVICE.into(),
    };
    assert!(cleanup.contains(&shutdown), "{cleanup:?}");
}

#[test]
fn a_runner_that_still_runs_stays_and_the_next_command_goes_on_with_it() {
    let running = StandIn::running();
    let kept = runner(running.proc.clone());
    let (_tmp, dir) = given_back(&[BOOTED, kept.clone()], std::slice::from_ref(&kept));
    assert_eq!(rows(&dir), [BOOTED, kept]);
    assert_eq!(admission(&dir), Admission::Adoptable);
}

// red when a pid that answers is taken for the process that was recorded
#[test]
fn a_runner_whose_pid_is_another_process_by_now_has_ended() {
    let another = StandIn::running();
    let recorded = runner(ProcIdentity {
        started_at: "Thu Jan  1 00:00:01 1970".into(),
        ..another.proc.clone()
    });
    let seeded = [BOOTED, recorded.clone()];
    let (_tmp, dir) = given_back(&seeded, &[recorded]);
    assert_eq!(rows(&dir), [BOOTED]);
}

// red when a row with nothing to compare is taken for one whose process ended
#[test]
fn a_runner_whose_row_has_no_start_time_stays() {
    let running = StandIn::running();
    let undated = runner(ProcIdentity {
        started_at: String::new(),
        ..running.proc.clone()
    });
    let seeded = [BOOTED, undated.clone()];
    let (_tmp, dir) = given_back(&seeded, std::slice::from_ref(&undated));
    assert_eq!(rows(&dir), [BOOTED, undated]);
}

// red when a supervisor is left without the row `runner down` finds it by
// and it restarts its runner from
#[test]
fn a_supervisor_that_runs_stays_with_the_runner_it_would_restart() {
    let running = StandIn::running();
    let supervisor = Resource::Supervisor {
        proc: running.proc.clone(),
    };
    let ended = runner(StandIn::ended());
    let seeded = [BOOTED, ended.clone(), supervisor.clone()];
    let (_tmp, dir) = given_back(&seeded, &[ended, supervisor]);
    assert_eq!(rows(&dir), seeded);
}

// red when a runner that was supervised is not supervised again after a cycle
#[test]
fn a_supervisor_that_ended_stays_with_the_runner_that_runs() {
    let running = StandIn::running();
    let kept = runner(running.proc.clone());
    let supervisor = Resource::Supervisor {
        proc: StandIn::ended(),
    };
    let seeded = [BOOTED, kept.clone(), supervisor.clone()];
    let (_tmp, dir) = given_back(&seeded, &[kept, supervisor]);
    assert_eq!(rows(&dir), seeded);
    assert_eq!(admission(&dir), Admission::Adoptable);
}

#[test]
fn what_ended_goes_kind_by_kind_and_what_runs_beside_it_stays() {
    let running = StandIn::running();
    let gone = StandIn::ended;
    let live = forward(running.proc.clone());
    let recording = Resource::Recording {
        path: "/nowhere/run.mov".into(),
        proc: gone(),
    };
    let seeded = [
        BOOTED,
        runner(gone()),
        Resource::Supervisor { proc: gone() },
        recording,
        live.clone(),
    ];
    let (_tmp, dir) = given_back(&seeded, &seeded[1..]);
    assert_eq!(rows(&dir), [BOOTED, live]);

    let live = runner(running.proc.clone());
    let seeded = [BOOTED, live.clone(), forward(gone())];
    let (_tmp, dir) = given_back(&seeded, &seeded[1..]);
    assert_eq!(rows(&dir), [BOOTED, live]);
}

// red when a runner that replaced the inherited one is kept unread
#[test]
fn a_runner_restarted_meanwhile_is_kept_only_while_it_runs() {
    let before = runner(StandIn::ended());
    let (_tmp, dir) = given_back(&[BOOTED, runner(StandIn::ended())], &[before]);
    assert_eq!(rows(&dir), [BOOTED]);
}

// red when the server on the device is forgotten with the process beside it
#[test]
fn an_android_runner_stays_since_its_server_is_on_the_device() {
    let ended = android_runner(StandIn::ended());
    let seeded = [BOOTED, ended.clone()];
    let (_tmp, dir) = given_back(&seeded, &[ended]);
    assert_eq!(rows(&dir), seeded);
}

#[test]
fn a_ledger_with_nothing_left_goes() {
    let ended = runner(StandIn::ended());
    let found_up = Resource::Booted { by_us: false };
    let (_tmp, dir) = given_back(&[found_up, ended.clone()], &[ended]);
    assert_eq!(store::read(&dir, DEVICE).expect("read"), None);
}
