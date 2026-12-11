//! A runner that ended before it was recorded is judged as one that ended
//! before it answered: the same log gives the same cause whichever of the
//! two smix saw first.

use super::*;
use std::os::unix::process::ExitStatusExt;

/// Every cause a log can name; the match makes a new one a compile error
/// here before it can be judged one way on one side only.
fn every_cause() -> [EndedBecause; 3] {
    let all = [
        EndedBecause::AnotherClient,
        EndedBecause::DidNotAttach,
        EndedBecause::Unrecognised,
    ];
    for because in all {
        match because {
            EndedBecause::AnotherClient
            | EndedBecause::DidNotAttach
            | EndedBecause::Unrecognised => {}
        }
    }
    all
}

fn ended(because: EndedBecause) -> AndroidUpError {
    AndroidUpError::Ended {
        port: 28080,
        status: std::process::ExitStatus::from_raw(1 << 8),
        because,
        tail: "a line".into(),
    }
}

fn exited(because: EndedBecause) -> AndroidUpError {
    AndroidUpError::Start(StartError::Exited {
        port: 28080,
        because,
        tail: "a line".into(),
        abandoned: smix_capsule::runner_android::Abandoned {
            pid: 4242,
            host: Ok(std::process::ExitStatus::from_raw(1 << 8)),
            device: Ok(()),
        },
    })
}

#[test]
fn a_runner_that_ended_before_it_was_recorded_is_judged_as_one_that_ended() {
    let mut judged = 0;
    for because in every_cause() {
        let (ended, exited) = (ended(because), exited(because));
        let fact = "\nIts process ended before it could be recorded in the device ledger";
        assert_eq!(
            exited.to_string(),
            format!("{ended}{fact}"),
            "{because:?}: the sentence is the ended one and the one fact"
        );
        let (ended, exited) = (not_up(ended, true), not_up(exited, true));
        assert_eq!(exited.whose(), ended.whose(), "{because:?}");
        judged += 1;
    }
    assert_eq!(judged, 3);
}

#[test]
fn a_runner_whose_log_names_no_cause_is_unjudged_on_both_sides() {
    let ended = not_up(ended(EndedBecause::Unrecognised), true);
    let exited = not_up(exited(EndedBecause::Unrecognised), true);
    // the mapping names no unknown cause of its own (places that do are
    // counted by name), so unknown here is the constructor that names what
    // it lacks
    assert_eq!(ended.whose(), Cause::Unknown);
    assert_eq!(exited.whose(), Cause::Unknown);
}
