//! Every variant of the iOS bring-up's errors, built as smix-capsule
//! builds it, mapped to whose failure it is; the sentence is kept whole.

use super::*;
use smix_capsule::left::Left;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;

fn io() -> std::io::Error {
    std::io::Error::from(std::io::ErrorKind::PermissionDenied)
}

fn exited() -> smix_simctl::DeviceControlError {
    smix_simctl::DeviceControlError::non_zero_exit("simctl launch", 1, "refused")
}

fn timed_out() -> smix_simctl::DeviceControlError {
    smix_simctl::DeviceControlError::Timeout {
        subcommand: "simctl launch".into(),
        ms: 1,
    }
}

fn attempts() -> Vec<(AttemptError, Cause)> {
    let status = std::process::ExitStatus::from_raw(256);
    vec![
        (
            AttemptError::Project(ProjectMissing::Named(PathBuf::from("made-up-p"))),
            Cause::Flow,
        ),
        (
            AttemptError::Project(ProjectMissing::Installed {
                last: PathBuf::from("made-up-r"),
                tried: vec![PathBuf::from("made-up-r")],
            }),
            Cause::Host,
        ),
        (AttemptError::RunnerDir(io()), Cause::Host),
        (
            AttemptError::Log {
                path: PathBuf::from("made-up-l"),
                error: io(),
            },
            Cause::Host,
        ),
        (AttemptError::LogHandle(io()), Cause::Host),
        (AttemptError::Spawn(io()), Cause::Host),
        (
            AttemptError::ExitedEarly {
                crash: Some("crashed".into()),
                status,
                log: "t".into(),
            },
            Cause::App,
        ),
        (
            AttemptError::ExitedEarly {
                crash: None,
                status,
                log: "t".into(),
            },
            Cause::Unknown,
        ),
        (
            AttemptError::DeviceNotReady {
                blocked: "Unlock".into(),
                timeout_secs: 1,
            },
            Cause::Device,
        ),
        (
            AttemptError::NoCommonWire {
                ours: &[1],
                theirs: vec![9],
            },
            Cause::Host,
        ),
        (
            AttemptError::VersionMismatch {
                cli: "2",
                runner: "1".into(),
            },
            Cause::Host,
        ),
        (
            AttemptError::NotReaped {
                pid: 1,
                timeout_secs: 1,
                error: io(),
            },
            Cause::Host,
        ),
        (AttemptError::Ledger("l".into()), Cause::Host),
        (AttemptError::Stop("s".into()), Cause::Host),
        (AttemptError::Forwarder("f".into()), Cause::Host),
        (
            AttemptError::ForwarderAfter {
                attempt: Box::new(AttemptError::DeviceNotReady {
                    blocked: "Unlock".into(),
                    timeout_secs: 1,
                }),
                forwarder: Err("left".into()),
            },
            Cause::Device,
        ),
        (
            AttemptError::ForwarderAfter {
                attempt: Box::new(AttemptError::ExitedEarly {
                    crash: None,
                    status,
                    log: "t".into(),
                }),
                forwarder: Ok("stopped".into()),
            },
            Cause::Unknown,
        ),
        // what the attempt leaves does not change whose failure it is
        (
            AttemptError::Left {
                error: Box::new(AttemptError::Ledger("l".into())),
                left: Left::SupervisorUnrecorded {
                    udid: "U".into(),
                    port: 1,
                    sup_pid: 2,
                },
            },
            Cause::Host,
        ),
    ]
}

fn ups() -> Vec<(UpError, Cause)> {
    let served = |by| UpError::Serving {
        by,
        message: "m".into(),
    };
    vec![
        (UpError::NoLedgers("n".into()), Cause::Host),
        (
            UpError::Fenced(Refused::Unanswered { device: "U".into() }),
            Cause::Flow,
        ),
        (UpError::NoApp, Cause::Flow),
        (UpError::RunnerUnread("r".into()), Cause::Host),
        (served(ServedBy::Another), Cause::Host),
        (served(ServedBy::Unrecorded), Cause::Host),
        (served(ServedBy::ThisUnusable), Cause::App),
        (UpError::NotSeconds("s".into()), Cause::Flow),
        (UpError::Attempt(AttemptError::Spawn(io())), Cause::Host),
        (
            UpError::GaveUp {
                message: "g".into(),
            },
            Cause::Device,
        ),
        (
            UpError::Relaunch {
                udid: "U".into(),
                bundle: Some("b".into()),
                error: exited(),
            },
            Cause::Unknown,
        ),
        (
            UpError::Relaunch {
                udid: "U".into(),
                bundle: None,
                error: timed_out(),
            },
            Cause::Host,
        ),
        (
            UpError::Cycle(Box::new(CycleError::NotRecorded(1))),
            Cause::Flow,
        ),
    ]
}

fn cycles() -> Vec<(CycleError, Cause)> {
    vec![
        (CycleError::NoLedgers("n".into()), Cause::Host),
        (CycleError::RunnerUnread("r".into()), Cause::Host),
        (CycleError::NotRecorded(1), Cause::Flow),
        (CycleError::Rebuild("r".into()), Cause::Host),
        (
            CycleError::Down(DownError::Refused("r".into())),
            Cause::Host,
        ),
        (
            CycleError::Down(DownError::Failed("f".into())),
            Cause::Unknown,
        ),
        (CycleError::Up(UpError::NoApp), Cause::Flow),
        (
            CycleError::Left {
                error: Box::new(CycleError::Up(UpError::NoApp)),
                left: Left::PreviousRunnerStopped {
                    udid: "U".into(),
                    port: 1,
                },
            },
            Cause::Flow,
        ),
    ]
}

fn supervisors() -> Vec<(SuperviseError, Cause)> {
    vec![
        (SuperviseError::NoLedgers("n".into()), Cause::Host),
        (SuperviseError::RunnerUnread("r".into()), Cause::Host),
        (SuperviseError::NotRecorded(1), Cause::Flow),
        (SuperviseError::NoLog("l".into()), Cause::Host),
        (
            SuperviseError::Storm {
                cycles: 5,
                window: std::time::Duration::from_secs(1),
            },
            Cause::Device,
        ),
        (
            SuperviseError::Cycle(CycleError::NotRecorded(1)),
            Cause::Flow,
        ),
        (
            SuperviseError::Cycle(CycleError::Down(DownError::Failed("f".into()))),
            Cause::Unknown,
        ),
    ]
}

fn read(said: String, judged: CliError, cause: Cause, wrong: &mut Vec<String>) {
    if judged.whose() != cause || judged.to_string() != said {
        wrong.push(format!(
            "{said:?} is {cause:?}'s and read {:?} {judged}",
            judged.whose()
        ));
    }
}

#[test]
fn every_step_of_an_ios_bring_up_says_whose_failure_it_is() {
    let mut wrong = Vec::new();
    let mut read_rows = 0;
    for (e, cause) in attempts() {
        read(e.to_string(), not_attempted(e), cause, &mut wrong);
        read_rows += 1;
    }
    for (e, cause) in ups() {
        read(e.to_string(), not_up(e), cause, &mut wrong);
        read_rows += 1;
    }
    for (e, cause) in cycles() {
        read(e.to_string(), not_cycled(e), cause, &mut wrong);
        read_rows += 1;
    }
    for (e, cause) in supervisors() {
        read(e.to_string(), not_supervised(e), cause, &mut wrong);
        read_rows += 1;
    }
    assert_eq!(wrong, Vec::<String>::new(), "{}", wrong.join("\n"));
    assert_eq!(read_rows, 18 + 13 + 8 + 7);
}

#[test]
fn a_bring_up_stopped_before_the_runner_says_whose_failure_it_is() {
    let prepared = || Some(CliError::said(Cause::Device, "the keyboard was not set"));
    let rows = [
        (BringUpError::NoLedgers("n".into()), None, Cause::Host),
        (
            BringUpError::Held {
                udid: "U".into(),
                holder: smix_lease::ProcIdentity {
                    pid: 4,
                    started_at: "then".into(),
                    cmd: "run".into(),
                },
            },
            None,
            Cause::Host,
        ),
        (
            BringUpError::NoRoom {
                udid: "U".into(),
                why: "w".into(),
            },
            None,
            Cause::Host,
        ),
        (
            BringUpError::Fenced(Refused::Unanswered { device: "U".into() }),
            None,
            Cause::Flow,
        ),
        (
            BringUpError::NotPrepared("p".into()),
            prepared(),
            Cause::Device,
        ),
        (BringUpError::NotPrepared("p".into()), None, Cause::Smix),
        (BringUpError::Runner(UpError::NoApp), None, Cause::Flow),
        (BringUpError::Android("a".into()), None, Cause::Smix),
        // a simulator left booted does not change whose failure it is
        (
            booted(BringUpError::NoLedgers("n".into())),
            None,
            Cause::Host,
        ),
        (
            booted(BringUpError::NotPrepared("p".into())),
            prepared(),
            Cause::Device,
        ),
        (
            booted(BringUpError::Runner(UpError::NoApp)),
            None,
            Cause::Flow,
        ),
    ];
    let mut read_rows = 0;
    for (e, kept, cause) in rows {
        let judged = not_brought_up(e, kept);
        assert_eq!(judged.whose(), cause, "{judged}");
        read_rows += 1;
    }
    assert_eq!(read_rows, 11);
}

fn booted(error: BringUpError) -> BringUpError {
    BringUpError::Left {
        error: Box::new(error),
        left: Left::SimulatorBooted { udid: "U".into() },
    }
}
