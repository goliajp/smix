//! A runner that ended before it was recorded is judged as one that ended
//! before it answered: the same log gives the same cause whichever of the
//! two smix saw first.

use super::*;
use std::os::unix::process::ExitStatusExt;

/// Every cause a log can name; the match makes a new one a compile error
/// here before it can be judged one way on one side only.
fn every_cause() -> [EndedBecause; 4] {
    let all = [
        EndedBecause::AnotherClient,
        EndedBecause::DidNotAttach,
        EndedBecause::Unrecognised,
        EndedBecause::Unread("Is a directory (os error 21)".into()),
    ];
    for because in &all {
        match because {
            EndedBecause::AnotherClient
            | EndedBecause::DidNotAttach
            | EndedBecause::Unrecognised
            | EndedBecause::Unread(_) => {}
        }
    }
    all
}

/// The places of an instrumentation that ended before it was recorded,
/// for the table of every place, beside the one in `later`.
pub(super) fn cases() -> Vec<(&'static str, AndroidUpError, bool, Cause)> {
    vec![(
        "record_or_abandon (exited, log unread)",
        exited(EndedBecause::Unread("Is a directory (os error 21)".into())),
        true,
        Cause::Unknown,
    )]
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
        let (ended, exited) = (ended(because.clone()), exited(because.clone()));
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
    assert_eq!(judged, 4);
}

fn not_healthy(because: EndedBecause) -> AndroidUpError {
    AndroidUpError::NotHealthy {
        secs: 1,
        because,
        tail: "a line".into(),
    }
}

#[test]
fn a_runner_whose_log_names_no_cause_or_was_not_read_is_unjudged_on_every_side() {
    // the mapping names no unknown cause of its own (places that do are
    // counted by name), so unknown here is the constructor that names what
    // it lacks
    let mut judged = 0;
    for because in [
        EndedBecause::Unrecognised,
        EndedBecause::Unread("Is a directory (os error 21)".into()),
    ] {
        for e in [
            ended(because.clone()),
            exited(because.clone()),
            not_healthy(because.clone()),
        ] {
            let said = e.to_string();
            assert_eq!(not_up(e, true).whose(), Cause::Unknown, "{said}");
            judged += 1;
        }
    }
    assert_eq!(judged, 6);
}

#[test]
fn a_runner_that_never_answered_is_judged_by_the_cause_its_log_names() {
    let mut judged = 0;
    for (because, cause) in [
        (EndedBecause::AnotherClient, Cause::Host),
        (EndedBecause::DidNotAttach, Cause::Device),
        (EndedBecause::Unrecognised, Cause::Unknown),
        (
            EndedBecause::Unread("Is a directory (os error 21)".into()),
            Cause::Unknown,
        ),
    ] {
        let said = format!("{because:?}");
        assert_eq!(not_up(not_healthy(because), true).whose(), cause, "{said}");
        judged += 1;
    }
    assert_eq!(judged, every_cause().len());
}
