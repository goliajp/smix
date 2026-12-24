//! A runner somebody else started on the device while this one was being
//! restarted: before the old one was stopped, and after the new one came up.

use super::*;
use crate::runner::{UpOptions, build_record, up_on_with};

/// What another `runner up --supervise` writes over the rows that are there,
/// its own command having ended, and the ledger as it leaves it.
pub(super) fn their_rows(leases: &LeaseDir, port: u16, theirs: &[ProcIdentity; 2]) -> Lease {
    let [runner, supervisor] = theirs;
    let supervisor = Resource::Supervisor {
        proc: supervisor.clone(),
    };
    for row in [runner_row(port, runner, "theirs.log"), supervisor] {
        add_resource(leases, SIMULATOR, row).expect("their row");
    }
    store::set_holder(leases, SIMULATOR, ended()).expect("their holder");
    store::read(leases, SIMULATOR)
        .expect("the ledger reads")
        .expect("it is there")
}

pub(super) fn theirs() -> [StandIn; 2] {
    ["xcodebuild-theirs", "smix-supervise-theirs"].map(StandIn::called)
}

/// A port where a runner answers whose session is gone and which cannot be
/// restarted in place. `asked` runs when it is asked to, and nothing listens
/// there after that.
fn a_runner_to_stop<T: Send + 'static>(
    asked: impl FnOnce(u16) -> T + Send + 'static,
) -> (u16, std::thread::JoinHandle<T>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    standins::keep_its_port(&listener);
    let port = listener.local_addr().expect("addr").port();
    let served = std::thread::spawn(move || {
        use std::io::{Read, Write};
        loop {
            let (mut sock, _) = listener.accept().expect("a connection");
            let mut request = [0u8; 2048];
            let n = sock.read(&mut request).expect("a request");
            let request = String::from_utf8_lossy(&request[..n]).into_owned();
            let (status, body) = if request.starts_with("GET /health") {
                (200, r#"{"ok":true}"#)
            } else if request.starts_with("GET /tree") {
                (500, r#"{"ok":false,"reason":"not-running","hint":"h"}"#)
            } else {
                assert!(request.starts_with("POST /soft-cycle"), "{request}");
                (404, r#"{"ok":false}"#)
            };
            let answer = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            if status == 404 {
                drop(listener);
                let said = asked(port);
                sock.write_all(answer.as_bytes()).expect("answer it");
                return said;
            }
            sock.write_all(answer.as_bytes()).expect("answer it");
        }
    });
    (port, served)
}

/// The commands that restart a recorded runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    Cycle,
    ForceRecover,
    Supervisor,
    SupervisorOfAPort,
}

const EVERY: [By; 4] = [
    By::Cycle,
    By::ForceRecover,
    By::Supervisor,
    By::SupervisorOfAPort,
];

/// Restart `m`'s runner, and what was said when that failed.
fn restart(m: &Machine, by: By) -> (Result<(), String>, BringUp) {
    let root = std::env::current_dir().expect("cwd");
    let mut bring_up = BringUp::that(Goes::Well);
    let ended = match by {
        By::Cycle => {
            cycle_with(&mut bring_up, &m.leases, &root, m.port, None).map_err(|e| e.to_string())
        }
        By::ForceRecover => up_on_with(
            &mut bring_up,
            &m.leases,
            &root,
            SIMULATOR,
            m.port,
            Some("dev.fixture"),
            None,
            UpOptions {
                force_recover: true,
                ..Default::default()
            },
            RunnerTarget::Simulator,
        )
        .map(|started| {
            assert_eq!(
                started,
                bring_up.started.as_ref().map(|s| s.proc.clone()),
                "another process is given back than the one started"
            );
        })
        .map_err(|e| e.to_string()),
        By::Supervisor | By::SupervisorOfAPort => {
            let which = usize::from(by == By::SupervisorOfAPort);
            let (ended, bring_up, _) = m.interrupted(m.lookups()[which], Goes::Well);
            return (ended.map_err(|e| e.to_string()), bring_up);
        }
    };
    (ended, bring_up)
}

/// A simulator whose runner is `old`, on a port `asked` is called from.
fn running_on(port: u16, old: &StandIn) -> Machine {
    let m = Machine::with(port, None);
    add_resource(&m.leases, SIMULATOR, runner_row(port, &old.proc, "old.log"))
        .expect("the runner that is there");
    m
}

// red when the teardown stops whichever runner the ledger names by then
#[test]
fn a_runner_that_took_the_place_of_the_one_to_restart_is_left_as_it_is() {
    in_a_process_of_its_own(
        "overtaken::a_runner_that_took_the_place_of_the_one_to_restart_is_left_as_it_is",
        || {
            for by in EVERY {
                let old = StandIn::called("xcodebuild-old");
                let theirs = theirs();
                let procs = [theirs[0].proc.clone(), theirs[1].proc.clone()];
                let (port, served) = a_runner_to_stop(move |port| {
                    let leases = machine_leases().expect("a machine directory");
                    their_rows(&leases, port, &procs)
                });
                let m = running_on(port, &old);
                let (ended, bring_up) = restart(&m, by);
                let said = ended.expect_err("the one to restart is not recorded any more");
                let theirs_then = served.join().expect("it was asked to restart");
                assert!(bring_up.sidecars_asked_for.is_empty(), "{by:?} started one");
                assert!(theirs.iter().all(StandIn::runs), "{by:?} stopped theirs");
                assert!(old.runs(), "{by:?} stopped a process");
                assert_eq!(m.lease(), theirs_then, "{by:?}");
                for part in [
                    format!("by now ({})", pid_and_start(&theirs[0].proc)),
                    format!("teardown is about ({})", pid_and_start(&old.proc)),
                    format!("`smix runner cycle --device {SIMULATOR}`"),
                    format!(
                        "`smix runner down --device {SIMULATOR}` stops it, unless another run holds it"
                    ),
                ] {
                    assert!(said.contains(&part), "{by:?}: {part:?} is missing: {said}");
                }
            }
        },
    );
}

#[test]
fn the_runner_a_restart_was_decided_about_is_stopped_and_replaced() {
    in_a_process_of_its_own(
        "overtaken::the_runner_a_restart_was_decided_about_is_stopped_and_replaced",
        || {
            for by in EVERY {
                let old = StandIn::called("xcodebuild-old");
                let (port, served) = a_runner_to_stop(|_| ());
                let m = running_on(port, &old);
                let (ended, bring_up) = restart(&m, by);
                ended.expect("the runner was restarted");
                served.join().expect("it was asked to restart");
                assert!(!old.runs(), "{by:?} left the old one");
                assert_eq!(bring_up.sidecars_asked_for, [false], "{by:?}");
                let new = bring_up.started.expect("a runner was started");
                assert!(new.runs(), "{by:?} stopped the new one");
                assert_eq!(m.runner(), Some(new.proc.clone()), "{by:?}");
            }
        },
    );
}

// red when a row with no start time is taken for another than itself
#[test]
fn a_runner_recorded_with_no_start_time_is_restarted() {
    in_a_process_of_its_own(
        "overtaken::a_runner_recorded_with_no_start_time_is_restarted",
        || {
            for by in EVERY {
                let mut old = StandIn::called("xcodebuild-old");
                old.proc.started_at.clear();
                let (port, served) = a_runner_to_stop(|_| ());
                let m = running_on(port, &old);
                let (ended, bring_up) = restart(&m, by);
                ended.expect("the runner was restarted");
                served.join().expect("it was asked to restart");
                let new = bring_up.started.expect("a runner was started");
                assert_eq!(m.runner(), Some(new.proc.clone()), "{by:?}");
            }
        },
    );
}

#[test]
fn a_runner_taken_down_before_it_could_be_restarted_is_not_started_again() {
    in_a_process_of_its_own(
        "overtaken::a_runner_taken_down_before_it_could_be_restarted_is_not_started_again",
        || {
            for by in EVERY {
                let old = StandIn::called("xcodebuild-old");
                let pipe = StandIn::called("forward-theirs");
                let forward = pipe.proc.clone();
                let (port, served) = a_runner_to_stop(move |port| {
                    let leases = machine_leases().expect("a machine directory");
                    store::retain_resources(&leases, SIMULATOR, |r| {
                        !matches!(r, Resource::Runner { .. })
                    })
                    .expect("the row goes");
                    // as a bring-up on a phone leaves it before its runner is there
                    let row = Resource::PortForward {
                        local_port: port,
                        device_port: port,
                        proc: forward,
                    };
                    add_resource(&leases, SIMULATOR, row).expect("their forward");
                    let signed = build_record::Signed {
                        team: "ZZTEAM0002".into(),
                        bundle_prefix: None,
                    };
                    build_record::write(&leases, SIMULATOR, Some(&signed)).expect("its build");
                });
                let m = running_on(port, &old);
                let (ended, bring_up) = restart(&m, by);
                let said = ended.expect_err("there is none to restart");
                served.join().expect("it was asked to restart");
                assert!(
                    said.contains(&format!("no longer records a runner for {SIMULATOR}")),
                    "{by:?}: {said}"
                );
                assert!(bring_up.sidecars_asked_for.is_empty(), "{by:?} started one");
                assert!(pipe.runs(), "{by:?} stopped the forward");
                store::remove(&m.leases, SIMULATOR).expect("the next case starts afresh");
            }
        },
    );
}

// red when a supervisor takes the row that is there for its own restart's
#[test]
fn a_supervisor_overtaken_after_its_restart_ends_and_leaves_the_other_s_rows() {
    in_a_process_of_its_own(
        "overtaken::a_supervisor_overtaken_after_its_restart_ends_and_leaves_the_other_s_rows",
        || {
            for which in [0, 1] {
                let m = Machine::hard(Some(&this_process()));
                let by = m.lookups()[which];
                let (ended, bring_up, log) = m.interrupted(by, Goes::Overtaken);
                let ended = ended.expect_err("the one it started is not the recorded one");
                let own = bring_up.started.expect("it started a runner");
                let (theirs, theirs_then) = bring_up.theirs.expect("another was started");
                let SuperviseError::Replaced {
                    udid,
                    watched,
                    recorded,
                } = &ended
                else {
                    panic!("{by:?}: {ended}");
                };
                assert_eq!(
                    (udid.as_str(), watched, recorded),
                    (
                        SIMULATOR,
                        &pid_and_start(&own.proc),
                        &pid_and_start(&theirs[0].proc)
                    ),
                    "{by:?}"
                );
                assert_eq!(m.lease(), theirs_then, "{by:?}");
                assert!(theirs.iter().all(StandIn::runs), "{by:?} stopped theirs");
                assert!(!own.runs(), "{by:?} left its own running unrecorded");
                assert!(log.ends_with("old.log"), "{by:?}: {}", log.display());
            }
        },
    );
}

/// `m`'s recorded runner, looked at by a supervisor whose restart gave back
/// `started`.
fn looked_at(m: &Machine, started: Option<&ProcIdentity>) -> Result<(), SuperviseError> {
    let root = std::env::current_dir().expect("cwd");
    let mut watched = Watched {
        phone: None,
        leases: &m.leases,
        root: &root,
        runner_project: None,
        device: Some(SIMULATOR),
        port: m.port,
        launcher: ended(),
        watches: Watches::Xcodebuild(root.join("old.log")),
    };
    watched.go_on_with_the_new(SIMULATOR, &m.holder, started)
}

// red when a pid alone, or no process at all, is taken for the one started
#[test]
fn a_runner_that_cannot_be_told_to_be_its_own_is_not_taken_on() {
    in_a_process_of_its_own(
        "overtaken::a_runner_that_cannot_be_told_to_be_its_own_is_not_taken_on",
        || {
            let there = StandIn::called("xcodebuild-there");
            let with_start = |started_at: &str| ProcIdentity {
                started_at: started_at.into(),
                ..there.proc.clone()
            };
            let (unread, earlier) = (with_start(""), with_start("Thu Jan  1 00:00:00 1970"));
            for (row, started) in [
                (&there.proc, None),
                (&there.proc, Some(&earlier)),
                (&there.proc, Some(&unread)),
                (&unread, Some(&unread)),
            ] {
                let m = Machine::hard(None);
                add_resource(&m.leases, SIMULATOR, runner_row(m.port, row, "old.log"))
                    .expect("a runner");
                let ended = looked_at(&m, started);
                assert!(
                    matches!(ended, Err(SuperviseError::Replaced { .. })),
                    "{started:?}: {ended:?}"
                );
                assert!(there.runs(), "{started:?}");
                assert_eq!(m.supervisors(), [], "{started:?}");
            }
            let m = running_on(a_port_answering_now(false), &there);
            looked_at(&m, Some(&there.proc)).expect("its own");
            assert_eq!(m.supervisors(), [this_process()]);
        },
    );
}

#[test]
fn a_runner_is_not_stopped_over_a_ledger_that_does_not_read() {
    in_a_process_of_its_own(
        "overtaken::a_runner_is_not_stopped_over_a_ledger_that_does_not_read",
        || {
            let own = StandIn::called("xcodebuild-own");
            let m = running_on(a_port_answering_now(false), &own);
            let ledger = store::lease_path(&m.leases, SIMULATOR).expect("a ledger's name");
            std::fs::write(ledger, "{not json").expect("damage it");
            let ended = looked_at(&m, Some(&own.proc));
            assert!(
                matches!(ended, Err(SuperviseError::RunnerUnread(_))),
                "{ended:?}"
            );
            assert!(own.runs(), "it may well be recorded");
        },
    );
}
