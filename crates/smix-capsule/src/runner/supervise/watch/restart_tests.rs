//! Who supervises a runner after the supervisor itself restarted it.
//!
//! Each case is run in a process of its own, which is the supervisor, under
//! a disposable machine directory with stand-ins first on `PATH`. The
//! bring-up is a stand-in that records a script as the runner; the port is
//! one the system gave the test, and no device is asked anything.

use super::*;
use crate::runner::{Attempt, RunnerTarget, cycle_with};
use smix_lease::store::{self, add_resource};
use smix_lease::{Lease, Resource};
use std::process::{Command, Stdio};

use crate::standins::{
    self, CASE, RECORDS_AND_LISTS, Started, a_port_answering_now, bring_up_in, ended, executable,
};

mod by_health;
mod holder;
mod overtaken;

const SIMULATOR: &str = "0F0F0F0F-1111-2222-3333-5555AAAA0C12";
const MARKER: &str = "** TEST INTERRUPTED **\n";

/// Run `case` as the supervisor process; the caller is that process when the
/// variable is already set.
fn in_a_process_of_its_own(name: &str, case: fn()) {
    if std::env::var(CASE).is_ok() {
        return case();
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().canonicalize().expect("it is there");
    executable(&root.join("xcrun"), RECORDS_AND_LISTS);
    std::fs::write(root.join("xcrun.lists"), standins::listing(SIMULATOR))
        .expect("what the listing says");
    let name = format!(
        "{}::{name}",
        module_path!().split_once("::").expect("a crate").1
    );
    let said = bring_up_in(&root, &name, "supervisor", &[]);
    assert!(said.contains("1 passed"), "{name} was not run:\n{said}");
}

/// A script that waits until it is told to end, a minute at most, ended with
/// the test. It holds none of the test's output, which is read to its end.
struct StandIn {
    proc: ProcIdentity,
    _ended_with_this: Started,
}

impl StandIn {
    fn called(name: &str) -> Self {
        let script = std::env::current_dir().expect("cwd").join(name);
        executable(
            &script,
            "trap 'exit 0' INT TERM\ni=0\nwhile [ $i -lt 1200 ]; do sleep 0.05; i=$((i+1)); done",
        );
        let child = Command::new("/bin/sh")
            .arg(&script)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the stand-in");
        let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(10));
        // between fork and exec the child's command line is still this test's
        let proc = loop {
            let look = deadline.look();
            let id = smix_lease::holder::identify_checked(child.id())
                .expect("the table answers")
                .expect("the stand-in runs");
            if id.cmd.contains(name) || deadline.passed_by(look) {
                break id;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(proc.cmd.contains(name), "{proc:?}");
        StandIn {
            proc,
            _ended_with_this: Started {
                pid_files: Vec::new(),
                children: vec![child],
            },
        }
    }

    fn runs(&self) -> bool {
        crate::runner_stop::running_recorded(&self.proc).expect("the table answers")
    }
}

fn this_process() -> ProcIdentity {
    smix_lease::holder::identify_checked(std::process::id())
        .expect("the table answers")
        .expect("this process runs")
}

fn runner_row(port: u16, proc: &ProcIdentity, log: &str) -> Resource {
    Resource::Runner {
        port,
        proc: proc.clone(),
        bundle: Some("dev.fixture".into()),
        log: Some(
            std::env::current_dir()
                .expect("cwd")
                .join(log)
                .display()
                .to_string(),
        ),
    }
}

/// What happens to the ledger around the bring-up.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Goes {
    Well,
    /// No runner comes up.
    Wrong,
    /// Another process takes the runner down before this one goes on.
    DownAgain,
    /// It comes up, and from then on this process can write no ledger.
    ThenUnwritable,
    /// Another process starts one too and writes its rows over this one's.
    Overtaken,
}

struct BringUp {
    goes: Goes,
    sidecars_asked_for: Vec<bool>,
    /// Who held the device once the new runner was recorded.
    holder_meanwhile: Option<ProcIdentity>,
    started: Option<StandIn>,
    /// The other's runner and supervisor, and the ledger with their rows.
    theirs: Option<([StandIn; 2], Lease)>,
}

impl BringUp {
    fn that(goes: Goes) -> Self {
        BringUp {
            goes,
            sidecars_asked_for: Vec::new(),
            holder_meanwhile: None,
            started: None,
            theirs: None,
        }
    }
}

impl BringUpAttempter for BringUp {
    #[allow(clippy::too_many_arguments, reason = "the attempter's own interface")]
    fn attempt(
        &mut self,
        ledger: &LeaseDir,
        _root: &Path,
        udid: &str,
        port: u16,
        _bundle: Option<&str>,
        _runner_project: Option<&Path>,
        _target: RunnerTarget<'_>,
        _record_enabled: bool,
        supervise: bool,
        _attach: bool,
        _timeout_secs: u64,
    ) -> Result<Attempt, AttemptError> {
        self.sidecars_asked_for.push(supervise);
        if self.goes == Goes::Wrong {
            return Err(AttemptError::Ledger("a made-up failure".into()));
        }
        let started = StandIn::called("xcodebuild-new");
        let runner = started.proc.clone();
        add_resource(ledger, udid, runner_row(port, &started.proc, "new.log"))
            .expect("record the new runner");
        self.started = Some(started);
        let lease = store::read(ledger, udid).expect("the ledger reads");
        self.holder_meanwhile = lease.map(|l| l.holder);
        match self.goes {
            Goes::DownAgain => {
                store::retain_resources(ledger, udid, |r| !matches!(r, Resource::Runner { .. }))
                    .expect("the row goes");
            }
            Goes::ThenUnwritable => {
                std::fs::create_dir(next_write(ledger)).expect("take the place of the next write");
            }
            Goes::Overtaken => {
                let theirs = overtaken::theirs();
                let procs = [theirs[0].proc.clone(), theirs[1].proc.clone()];
                self.theirs = Some((theirs, overtaken::their_rows(ledger, port, &procs)));
            }
            Goes::Well | Goes::Wrong => {}
        }
        Ok(Attempt::Up { runner })
    }
}

/// Where this process writes the simulator's ledger before it is moved into
/// place. A directory there has the write fail, for root as for anybody.
fn next_write(ledger: &LeaseDir) -> PathBuf {
    let name = format!(".{SIMULATOR}.{}.tmp", std::process::id());
    ledger.path().join(name)
}

struct Machine {
    leases: LeaseDir,
    port: u16,
    /// The command that brought the first runner up, and has ended.
    holder: ProcIdentity,
}

impl Machine {
    /// A simulator smix booted, with a recorded runner on `port` that has
    /// ended, and `supervisor` recorded beside it.
    fn with(port: u16, supervisor: Option<&ProcIdentity>) -> Self {
        let leases = machine_leases().expect("a machine directory");
        assert!(
            leases
                .path()
                .starts_with(std::env::current_dir().expect("cwd")),
            "the ledgers are not this test's: {}",
            leases.path().display()
        );
        let holder = ended();
        store::record_boot(&leases, SIMULATOR, true).expect("smix booted it");
        std::fs::write("old.log", "").expect("the old runner's log");
        std::fs::write("new.log", "").expect("the new runner's log");
        add_resource(&leases, SIMULATOR, runner_row(port, &ended(), "old.log")).expect("a runner");
        if let Some(proc) = supervisor {
            let row = Resource::Supervisor { proc: proc.clone() };
            add_resource(&leases, SIMULATOR, row).expect("a supervisor");
        }
        store::set_holder(&leases, SIMULATOR, holder.clone()).expect("its holder");
        Machine {
            leases,
            port,
            holder,
        }
    }

    fn hard(supervisor: Option<&ProcIdentity>) -> Self {
        Self::with(a_port_answering_now(false), supervisor)
    }

    fn lease(&self) -> Lease {
        store::read(&self.leases, SIMULATOR)
            .expect("the ledger reads")
            .expect("the boot row stays")
    }

    fn runner(&self) -> Option<ProcIdentity> {
        let recorded = find_recorded(&self.leases, Lookup::Device(SIMULATOR));
        recorded.expect("the ledger reads").map(|r| r.proc)
    }

    fn supervisors(&self) -> Vec<ProcIdentity> {
        let lease = self.lease();
        let rows = lease.known_resources().filter_map(|r| match r {
            Resource::Supervisor { proc } => Some(proc.clone()),
            _ => None,
        });
        rows.collect()
    }

    /// This process watches the recorded runner, sees it was interrupted and
    /// cycles it.
    fn interrupted(
        &self,
        by: Lookup<'_>,
        goes: Goes,
    ) -> (Result<(), SuperviseError>, BringUp, PathBuf) {
        let root = std::env::current_dir().expect("cwd");
        let (runner, watches) = attach(&self.leases, by, None).expect("a runner is recorded");
        let Watches::Xcodebuild(log) = watches else {
            panic!("an iOS runner is recorded");
        };
        std::fs::write(&log, MARKER).expect("write the marker");
        let mut watched = Watched {
            phone: None,
            leases: &self.leases,
            root: &root,
            runner_project: None,
            device: match by {
                Lookup::Device(udid) => Some(udid),
                Lookup::Port(_) => None,
            },
            port: self.port,
            launcher: runner.proc,
            watches: Watches::Xcodebuild(log),
        };
        let mut bring_up = BringUp::that(goes);
        let mut state = Supervisor::default();
        let ended = watched.poll(&mut state, &mut bring_up);
        if ended.is_ok() {
            assert_eq!(state.recent_cycles.len(), 1, "nothing was cycled");
            // the count of cycles goes on, and so does the watch
            watched
                .poll(&mut state, &mut bring_up)
                .expect("it goes on with the runner it watches now");
            assert_eq!(state.recent_cycles.len(), 1);
        }
        let Watches::Xcodebuild(log) = watched.watches else {
            panic!("it watches an iOS runner");
        };
        (ended, bring_up, log)
    }

    fn lookups(&self) -> [Lookup<'static>; 2] {
        [Lookup::Device(SIMULATOR), Lookup::Port(self.port)]
    }
}

fn one_recorded_supervisor_after(recorded: impl Fn() -> Option<ProcIdentity>) {
    let mut checked = 0;
    for which in [0, 1] {
        let m = Machine::hard(recorded().as_ref());
        let by = m.lookups()[which];
        let (ended, bring_up, log) = m.interrupted(by, Goes::Well);
        ended.expect("the runner was restarted");
        assert_eq!(bring_up.sidecars_asked_for, [false], "{by:?}");
        assert_eq!(m.supervisors(), [this_process()], "{by:?}");
        // a live holder would have every other process's `runner down` refused
        assert_eq!(m.lease().holder, m.holder, "{by:?}");
        assert!(log.ends_with("new.log"), "{by:?}: {}", log.display());
        checked += 1;
    }
    assert_eq!(checked, 2);
}

// red when a supervisor's own restart asks for another sidecar
#[test]
fn a_recorded_supervisor_stays_the_one_after_its_hard_restart() {
    in_a_process_of_its_own(
        "a_recorded_supervisor_stays_the_one_after_its_hard_restart",
        || one_recorded_supervisor_after(|| Some(this_process())),
    );
}

#[test]
fn a_supervisor_started_by_hand_is_recorded_once_it_restarted_the_runner() {
    in_a_process_of_its_own(
        "a_supervisor_started_by_hand_is_recorded_once_it_restarted_the_runner",
        || one_recorded_supervisor_after(|| None),
    );
}

#[test]
fn a_sidecar_recorded_before_is_ended_by_another_supervisor_s_hard_restart() {
    in_a_process_of_its_own(
        "a_sidecar_recorded_before_is_ended_by_another_supervisor_s_hard_restart",
        || {
            let sidecars = std::cell::RefCell::new(Vec::new());
            one_recorded_supervisor_after(|| {
                let other = StandIn::called("smix-supervise-other");
                let proc = other.proc.clone();
                sidecars.borrow_mut().push(other);
                Some(proc)
            });
            let sidecars = sidecars.into_inner();
            assert_eq!(sidecars.len(), 2);
            assert!(sidecars.iter().all(|s| !s.runs()), "a sidecar still runs");
        },
    );
}

#[test]
fn a_command_s_cycle_ends_the_recorded_sidecar_and_asks_for_a_new_one() {
    in_a_process_of_its_own(
        "a_command_s_cycle_ends_the_recorded_sidecar_and_asks_for_a_new_one",
        || {
            let sidecar = StandIn::called("smix-supervise-recorded");
            let m = Machine::hard(Some(&sidecar.proc));
            let root = std::env::current_dir().expect("cwd");
            let mut bring_up = BringUp::that(Goes::Well);
            cycle_with(&mut bring_up, &m.leases, &root, m.port, None).expect("it was cycled");
            assert_eq!(bring_up.sidecars_asked_for, [true]);
            assert!(!sidecar.runs(), "the recorded sidecar still runs");
            assert_eq!(m.supervisors(), []);
        },
    );
}

#[test]
fn a_runner_that_recovered_in_place_leaves_the_ledger_as_it_was() {
    in_a_process_of_its_own(
        "a_runner_that_recovered_in_place_leaves_the_ledger_as_it_was",
        || {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            let port = listener.local_addr().expect("addr").port();
            std::thread::spawn(move || {
                use std::io::{Read, Write};
                for mut sock in listener.incoming().flatten() {
                    if sock.read(&mut [0u8; 2048]).expect("a request") > 0 {
                        sock.write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\
                              Connection: close\r\n\r\n{\"ok\":true}",
                        )
                        .expect("answer it");
                    }
                }
            });
            let mut checked = 0;
            for supervisor in [None, Some(this_process()), Some(ended())] {
                for which in [0, 1] {
                    let m = Machine::with(port, supervisor.as_ref());
                    let before = m.lease();
                    let (ended, bring_up, _) = m.interrupted(m.lookups()[which], Goes::Wrong);
                    ended.expect("the runner recovered");
                    assert!(bring_up.sidecars_asked_for.is_empty(), "it was restarted");
                    assert_eq!(m.lease(), before);
                    checked += 1;
                }
            }
            assert_eq!(checked, 6);
        },
    );
}

#[test]
fn a_restart_that_leaves_no_runner_ends_the_supervisor_and_records_none() {
    in_a_process_of_its_own(
        "a_restart_that_leaves_no_runner_ends_the_supervisor_and_records_none",
        || {
            let mut checked = 0;
            for (goes, sentence) in [
                (Goes::Wrong, "a made-up failure"),
                (Goes::DownAgain, "there is none to supervise"),
            ] {
                for which in [0, 1] {
                    let m = Machine::hard(Some(&this_process()));
                    let (ended, bring_up, _) = m.interrupted(m.lookups()[which], goes);
                    let said = ended.expect_err("no runner is left to watch").to_string();
                    assert!(said.contains(sentence), "{said}");
                    assert_eq!(m.supervisors(), [], "{said}");
                    let unrecorded = bring_up.started.iter().any(StandIn::runs);
                    assert!(!unrecorded, "what it started runs on, recorded nowhere");
                    checked += 1;
                }
            }
            assert_eq!(checked, 4);
        },
    );
}

#[test]
fn a_supervisor_that_cannot_be_recorded_says_the_runner_is_up_and_unwatched() {
    in_a_process_of_its_own(
        "a_supervisor_that_cannot_be_recorded_says_the_runner_is_up_and_unwatched",
        || {
            let m = Machine::hard(None);
            let (ended, bring_up, _) = m.interrupted(m.lookups()[0], Goes::ThenUnwritable);
            let said = ended.expect_err("nothing could be recorded").to_string();
            for part in [
                format!("this supervisor (pid {})", std::process::id()),
                "the runner is up and nothing watches it".into(),
                format!("recorded on port {}", m.port),
                format!("smix runner down --device {SIMULATOR} stops it"),
            ] {
                assert!(said.contains(&part), "{part:?} is missing: {said}");
            }
            assert_eq!(m.supervisors(), []);
            let runner = bring_up.started.expect("a runner was started");
            assert!(runner.runs(), "the runner was stopped");
        },
    );
}
