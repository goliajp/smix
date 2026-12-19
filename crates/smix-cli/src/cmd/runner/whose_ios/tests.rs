//! Every variant of the iOS bring-up's errors, built as smix-capsule
//! builds it, mapped to whose failure it is; the sentence is kept whole.

use super::*;
use smix_capsule::left::Left;
use smix_capsule::runner::{CycleTrigger, SessionProbe};

mod attempts;
use attempts::{attempts, exited, io, timed_out};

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

fn gone() -> SessionProbe {
    SessionProbe::Gone {
        reason: "not-running".into(),
        hint: "reinstalled out from under the runner".into(),
    }
}

/// This runner on the port, whose session the probe read as `probe`.
fn unusable(probe: SessionProbe) -> UpError {
    UpError::Serving {
        by: ServedBy::ThisUnusable { probe },
        message: "m".into(),
    }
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
        (
            UpError::PortRecordedForAnother {
                port: 1,
                device: "U".into(),
                what: smix_capsule::runner_rows::RowKind::PortForward,
                pid: 2,
                message: "m".into(),
            },
            Cause::Host,
        ),
        (served(ServedBy::Another), Cause::Host),
        (served(ServedBy::Unrecorded), Cause::Host),
        (unusable(gone()), Cause::App),
        // a usable session is reported up, never refused
        (unusable(SessionProbe::Usable), Cause::Smix),
        (
            unusable(SessionProbe::Silent {
                detail: "connected, then nothing before the deadline".into(),
            }),
            Cause::Unknown,
        ),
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
        (CycleError::DeviceNotRecorded("U".into()), Cause::Flow),
        (
            CycleError::PortShared {
                port: 1,
                message: "m".into(),
            },
            Cause::Host,
        ),
        (CycleError::Rebuild("r".into()), Cause::Host),
        (CycleError::Down(DownError::refused(None, "r")), Cause::Host),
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
        (SuperviseError::DeviceNotRecorded("U".into()), Cause::Flow),
        (
            SuperviseError::MovedPort {
                udid: "U".into(),
                watched: 1,
                recorded: 2,
            },
            Cause::Host,
        ),
        (
            SuperviseError::Replaced {
                udid: "U".into(),
                watched: "pid 1".into(),
                recorded: "pid 2".into(),
            },
            Cause::Host,
        ),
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
    assert_eq!(read_rows, 20 + 17 + 10 + 11);
}

mod bring_up;
