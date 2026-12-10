//! Every variant of the iOS bring-up's errors, built as smix-capsule
//! builds it, mapped to whose failure it is; the sentence is kept whole.

use super::*;
use smix_capsule::left::Left;
use smix_capsule::runner::CycleTrigger;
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

/// A bring-up that ran out of time, as `ios_up` builds it from the verdict.
fn gave_up(gap: Option<&str>) -> UpError {
    let verdict = smix_capsule::runner::decide_after_timeout(
        smix_capsule::runner::RunnerTarget::Simulator,
        None,
        false,
        false,
        gap,
        1,
        "t",
    );
    let smix_capsule::runner::AfterTimeout::GiveUp { waited, message } = verdict else {
        panic!("no app named stops at once: {verdict:?}");
    };
    UpError::GaveUp { waited, message }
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
        // the wait includes xcodebuild building the runner
        (gave_up(None), Cause::Host),
        (gave_up(Some("not-running")), Cause::Device),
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
        (CycleError::Down(DownError::Failed("f".into())), Cause::Host),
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

fn storm(trigger: CycleTrigger) -> SuperviseError {
    SuperviseError::Storm {
        cycles: 5,
        window: std::time::Duration::from_secs(1),
        trigger,
    }
}

fn supervisors() -> Vec<(SuperviseError, Cause)> {
    vec![
        (SuperviseError::NoLedgers("n".into()), Cause::Host),
        (SuperviseError::RunnerUnread("r".into()), Cause::Host),
        (SuperviseError::NotRecorded(1), Cause::Flow),
        (SuperviseError::NoLog("l".into()), Cause::Host),
        // both triggers are read on this machine: the supervisor's own probe
        // of the port, and xcodebuild's log
        (storm(CycleTrigger::Health), Cause::Host),
        (
            storm(CycleTrigger::XcodebuildLog {
                line: "** TEST INTERRUPTED **".into(),
            }),
            Cause::Host,
        ),
        (
            SuperviseError::Cycle(CycleError::NotRecorded(1)),
            Cause::Flow,
        ),
        (
            SuperviseError::Cycle(CycleError::Down(DownError::Failed("f".into()))),
            Cause::Host,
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
    assert_eq!(read_rows, 18 + 14 + 8 + 8);
}

mod bring_up;
