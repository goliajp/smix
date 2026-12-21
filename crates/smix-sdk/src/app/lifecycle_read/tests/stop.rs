//! The stop read: answered at the first look that reads the app gone.

use std::time::Duration;

use smix_error::Cause;
use smix_runner_wire::{ReadOutcome, ReadValue};
use smix_simctl::registry::DeviceKind;

use super::super::{Asked, StopRead, stopped_with};
use super::{APP, StandIn};

async fn stop_of(stand_in: &StandIn, kind: DeviceKind) -> StopRead {
    stopped_with(&Asked::of("emulator-6554", kind, APP, None), stand_in).await
}

fn outcome(read: &StopRead) -> Option<ReadOutcome> {
    read.verdict.as_ref().err().map(|not| not.read_outcome())
}

fn gone_after(after: Duration) -> StandIn {
    StandIn {
        pids: Box::new(move |_, at| Ok(if at < after { vec![4242] } else { vec![] })),
        ..StandIn::new()
    }
}

#[tokio::test(start_paused = true)]
async fn no_process_and_none_under_another_name_is_stopped_read_once() {
    let stand_in = gone_after(Duration::from_millis(250));
    let read = stop_of(&stand_in, DeviceKind::Emulator).await;
    assert_eq!(read.verdict, Ok(()));
    assert!(read.read_once);
    assert_eq!(read.took, Duration::from_millis(300));
    assert_eq!(stand_in.count(&format!("ps {APP}:")), 1);
}

#[tokio::test(start_paused = true)]
async fn no_process_of_its_own_name_and_one_under_another_is_unread_naming_it() {
    let stand_in = StandIn {
        names: Ok(vec![format!("{APP}:sync")]),
        ..StandIn::new()
    };
    let read = stop_of(&stand_in, DeviceKind::Emulator).await;
    let not = read.verdict.expect_err("unread");
    assert_eq!(not.read_outcome(), ReadOutcome::Unread);
    assert!(not.why().contains(&format!("{APP}:sync")), "{}", not.why());
}

#[tokio::test(start_paused = true)]
async fn a_process_still_there_run_for_another_user_is_unread() {
    let stand_in = StandIn {
        user_of: Ok(Some(10)),
        ..gone_after(Duration::MAX)
    };
    let read = stop_of(&stand_in, DeviceKind::Emulator).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
    let unread_user = StandIn {
        user_of: Ok(None),
        ..gone_after(Duration::MAX)
    };
    let read = stop_of(&unread_user, DeviceKind::Emulator).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
}

#[tokio::test(start_paused = true)]
async fn a_process_still_there_for_the_user_at_the_bound_differs() {
    let stand_in = gone_after(Duration::MAX);
    let read = stop_of(&stand_in, DeviceKind::Emulator).await;
    let not = read.verdict.expect_err("differs");
    assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
    assert_eq!(not.whose(), Some(Cause::Device));
    let crate::looked::Unverified::Differs(differs) = &not else {
        unreachable!()
    };
    assert_eq!(differs.read(), &ReadValue::flag(true));
    assert!(read.took >= crate::looked::BOUND);
    assert!(stand_in.names().contains(&"user of 4242".to_owned()));
}

#[tokio::test(start_paused = true)]
async fn a_simulator_app_is_read_gone_by_launchd_or_differs_at_the_bound() {
    let gone = StandIn {
        process: Box::new(|_, at| Ok(at < Duration::from_millis(150))),
        ..StandIn::new()
    };
    let read = stop_of(&gone, DeviceKind::Simulator).await;
    assert_eq!(read.verdict, Ok(()));
    assert_eq!(read.read_through, "the simulator's launchd");
    let read = stop_of(&StandIn::new(), DeviceKind::Simulator).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Differs));
}

#[tokio::test(start_paused = true)]
async fn a_process_still_listed_at_one_look_that_outlasts_the_bound_is_unread() {
    let stand_in = StandIn {
        process_takes: crate::looked::BOUND + Duration::from_secs(1),
        ..StandIn::new()
    };
    let read = stop_of(&stand_in, DeviceKind::Simulator).await;
    let not = read.verdict.expect_err("unread");
    assert_eq!(not.read_outcome(), ReadOutcome::Unread, "{not:?}");
    assert_eq!(stand_in.count(&format!("launchd {APP}")), 1);
}

#[tokio::test(start_paused = true)]
async fn a_process_that_changes_between_the_last_two_looks_is_unread() {
    let stand_in = StandIn {
        pids: Box::new(|_, at| Ok(vec![4242 + u32::from(at.as_millis() % 200 >= 100)])),
        ..StandIn::new()
    };
    let read = stop_of(&stand_in, DeviceKind::Emulator).await;
    let not = read.verdict.expect_err("unread");
    assert_eq!(not.read_outcome(), ReadOutcome::Unread, "{not:?}");
    assert_eq!(not.last_reads().map(|_| ()), Some(()), "{not:?}");
}
