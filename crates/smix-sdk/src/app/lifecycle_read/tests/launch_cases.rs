//! The cases `smix sim launch` and `smix sim terminate` read, case for
//! case, through the one launch read and the one stop read: what each comes
//! to now that the command line asks the SDK.

use std::time::Duration;

use serde_json::json;
use smix_error::{Cause, FailureCode};
use smix_runner_wire::{ReadOutcome, ReadValue, Window, Windows};
use smix_simctl::registry::DeviceKind;

use super::super::{Asked, Drew, LaunchRead, launched_with, stopped_with};
use super::{APP, OTHER, StandIn, resumed, resumed_null, runner};
use crate::looked::Unverified;

const NO_LINE: &str = "Display #0\n";
const UNPARSED: &str = "  ResumedActivity: ActivityRecord{91f u0 nothing}\n";

async fn on_android(stand_in: &StandIn, with_runner: bool) -> LaunchRead {
    let client = runner();
    let asked = Asked::of(
        "emulator-5554",
        DeviceKind::Emulator,
        APP,
        with_runner.then_some(&client),
    )
    .drew(Drew::Drawn);
    launched_with(&asked, stand_in).await
}

async fn on_a_simulator(stand_in: &StandIn) -> LaunchRead {
    let asked = Asked::of("SIM-1", DeviceKind::Simulator, APP, None);
    launched_with(&asked, stand_in).await
}

/// A device without a runner whose dump is `dump` at every look.
fn dumping(dump: impl Fn(Duration) -> String + Send + Sync + 'static) -> StandIn {
    StandIn {
        dump: Box::new(move |at| Ok(dump(at))),
        windows: Box::new(|_| Ok(Windows::default())),
        ..StandIn::new()
    }
}

/// The app resumed for 100 ms, then `then`.
fn lost_to(then: impl Into<String>) -> StandIn {
    let then = then.into();
    dumping(move |at| {
        if at < Duration::from_millis(100) {
            resumed(APP)
        } else {
            then.clone()
        }
    })
}

fn other() -> String {
    resumed(OTHER)
}

fn null() -> String {
    resumed_null()
}

fn outcome(read: &LaunchRead) -> Option<ReadOutcome> {
    read.verdict.as_ref().err().map(Unverified::read_outcome)
}

fn read_of(not: &Unverified) -> Option<&ReadValue> {
    match not {
        Unverified::Differs(differs) => Some(differs.read()),
        Unverified::Unread(_) => None,
    }
}

/// What `dumpsys activity activities` prints at a time since the launch.
type Dump = fn(Duration) -> String;
/// Whether launchd lists an app at a time since the launch.
type Listing = fn(&str, Duration) -> Result<bool, String>;

#[tokio::test(start_paused = true)]
async fn without_a_runner_the_resumed_activity_is_what_is_read() {
    use ReadOutcome::{Differs, Unread};
    assert_eq!(
        on_android(&dumping(|_| resumed(APP)), false).await.verdict,
        Ok(())
    );
    let cases: [(Dump, ReadOutcome); 5] = [
        (|_| null(), Differs),
        (|_| String::new(), Unread),
        (|_| NO_LINE.to_owned(), Unread),
        (|_| UNPARSED.to_owned(), Unread),
        // another package resumed in a task whose owner is not read
        (|_| other(), Unread),
    ];
    let mut checked = 1;
    for (dump, want) in cases {
        let read = on_android(&dumping(dump), false).await;
        assert_eq!(outcome(&read), Some(want), "{read:?}");
        checked += 1;
    }
    let offline = StandIn {
        dump: Box::new(|_| Err("offline".into())),
        ..StandIn::new()
    };
    let read = on_android(&offline, false).await;
    assert_eq!(outcome(&read), Some(Unread));
    assert!(read.verdict.unwrap_err().why().contains("offline"));
    assert_eq!(checked + 1, 7);
}

#[tokio::test(start_paused = true)]
async fn an_empty_resumed_line_leaves_the_launch_unread() {
    let read = on_android(&dumping(|_| "  ResumedActivity:".to_owned()), false).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread), "{read:?}");
}

#[tokio::test(start_paused = true)]
async fn an_app_that_was_read_and_lost_is_said_with_what_is_read_now() {
    use ReadOutcome::{Differs, Unread};
    let cases = [
        (lost_to(other()), Unread),
        (lost_to(null()), Differs),
        (lost_to(NO_LINE), Unread),
        (lost_to(UNPARSED), Unread),
    ];
    let mut checked = 0;
    for (stand_in, want) in cases {
        let read = on_android(&stand_in, false).await;
        assert_eq!(outcome(&read), Some(want), "{read:?}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}

/// With a runner up every ending says how long it looked, a look that
/// failed included: the time it took to fail.
#[tokio::test(start_paused = true)]
async fn a_wait_that_ran_out_says_how_long_it_looked_and_a_failed_look_does_not() {
    use ReadOutcome::{Differs, Unread};
    let system_ui = || {
        Ok(Windows {
            windows: vec![Window {
                kind: 3,
                package: smix_runner_wire::windows::SYSTEM_UI.into(),
                readable: true,
                focused: true,
            }],
        })
    };
    let cases = [
        (
            StandIn {
                windows: Box::new(|_| Err("refused".into())),
                ..StandIn::new()
            },
            Unread,
            Duration::ZERO,
        ),
        (
            dumping(|_| resumed(APP)),
            Unread,
            super::super::android::WITHIN,
        ),
        (
            StandIn {
                dump: Box::new(|_| Ok(null())),
                windows: Box::new(move |_| system_ui()),
                ..StandIn::new()
            },
            Unread,
            Duration::ZERO,
        ),
        (
            dumping(|_| other()),
            Unread,
            super::super::android::OTHER_FOR,
        ),
        (dumping(|_| null()), Differs, super::super::android::WITHIN),
    ];
    let mut checked = 0;
    for (stand_in, want, took) in cases {
        let read = on_android(&stand_in, true).await;
        assert_eq!(outcome(&read), Some(want), "{read:?}");
        assert!(read.took >= took, "{read:?}");
        checked += 1;
    }
    assert_eq!(checked, 5);
    let read = on_android(&StandIn::new(), true).await;
    assert_eq!((read.verdict, read.took), (Ok(()), Duration::ZERO));
}

#[tokio::test(start_paused = true)]
async fn launchd_says_whether_it_read_an_app_process() {
    use ReadOutcome::{Differs, Unread};
    let stays = on_a_simulator(&StandIn::new()).await;
    let not = stays.verdict.expect_err("no runner was asked");
    assert_eq!(not.read_outcome(), Unread);
    assert_eq!(stays.running.as_deref(), Some(APP));
    let cases: [(Listing, ReadOutcome); 3] = [
        (|_, at| Ok(at < Duration::from_millis(100)), Differs),
        (|_, _| Ok(false), Differs),
        (|_, _| Err("offline".into()), Unread),
    ];
    let mut checked = 1;
    for (process, want) in cases {
        let stand_in = StandIn {
            process: Box::new(process),
            ..StandIn::new()
        };
        assert_eq!(outcome(&on_a_simulator(&stand_in).await), Some(want));
        checked += 1;
    }
    assert_eq!(checked, 4);
}

#[tokio::test(start_paused = true)]
async fn launch_mismatches_keep_the_observed_values_and_the_causes() {
    let running = || ReadValue::of(json!({ "running": null }));
    let none = || ReadValue::of(json!({ "resumed": null }));
    let not_running = FailureCode::AppNotRunning.usual_cause();
    let in_front = FailureCode::AppNotInForeground.usual_cause();
    let behind = |stand_in: StandIn| StandIn {
        pids: Box::new(|_, _| Ok(vec![4242])),
        ..stand_in
    };
    let lost = StandIn {
        process: Box::new(|_, at| Ok(at < Duration::from_millis(100))),
        ..StandIn::new()
    };
    let never = StandIn {
        process: Box::new(|_, _| Ok(false)),
        ..StandIn::new()
    };
    let cases = [
        (on_a_simulator(&lost).await, Some((running(), not_running))),
        (on_a_simulator(&never).await, Some((running(), not_running))),
        (on_android(&lost_to(other()), false).await, None),
        (on_android(&dumping(|_| other()), false).await, None),
        (
            on_android(&lost_to(null()), false).await,
            Some((none(), not_running)),
        ),
        (
            on_android(&behind(dumping(|_| null())), false).await,
            Some((none(), in_front)),
        ),
        (
            on_android(&behind(dumping(|_| null())), true).await,
            Some((none(), in_front)),
        ),
        (
            on_android(
                &StandIn {
                    dump: Box::new(|_| Ok(null())),
                    windows: Box::new(|_| {
                        Ok(Windows {
                            windows: vec![Window {
                                kind: 3,
                                package: smix_runner_wire::windows::SYSTEM_UI.into(),
                                readable: true,
                                focused: true,
                            }],
                        })
                    }),
                    ..StandIn::new()
                },
                true,
            )
            .await,
            None,
        ),
    ];
    let (mut reads_checked, mut causes_checked) = (0, 0);
    for (read, want) in cases {
        let not = read.verdict.as_ref().expect_err("not in front");
        match want {
            Some((value, cause)) => {
                assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
                assert_eq!(read_of(not), Some(&value), "{not:?}");
                assert_eq!(not.whose(), Some(cause), "{not:?}");
                causes_checked += 1;
            }
            None => assert_eq!(not.read_outcome(), ReadOutcome::Unread, "{not:?}"),
        }
        reads_checked += 1;
    }
    assert_eq!(reads_checked, 8);
    assert_eq!(causes_checked, 5);
}

/// launchd is looked at once more after the reads, so a process never
/// listed is read at two looks at least, and names no cause by itself.
#[tokio::test(start_paused = true)]
async fn a_process_never_listed_reads_the_same_at_its_last_two_looks() {
    let stand_in = StandIn {
        process: Box::new(|_, _| Ok(false)),
        ..StandIn::new()
    };
    let read = on_a_simulator(&stand_in).await;
    let not = read.verdict.expect_err("not running");
    assert_eq!(
        read_of(&not),
        Some(&ReadValue::of(json!({ "running": null })))
    );
    assert!(stand_in.count(&format!("launchd {APP}")) >= 2);
}

#[tokio::test(start_paused = true)]
async fn a_launch_lost_at_the_last_look_is_still_changing_and_says_it_was_read() {
    let lost = StandIn {
        process: Box::new(|_, at| Ok(at < Duration::from_millis(300))),
        ..StandIn::new()
    };
    let read = on_a_simulator(&lost).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Differs), "{read:?}");
    let read = on_android(&lost_to(other()), false).await;
    let not = read.verdict.expect_err("unread");
    let Unverified::Unread(unread) = &not else {
        unreachable!("{not:?}")
    };
    assert!(unread.last_reads().is_none(), "{not:?}");
    let changing = dumping(|at| {
        if (at.as_millis() / 50) % 2 == 0 {
            null()
        } else {
            other()
        }
    });
    let not = on_android(&changing, false)
        .await
        .verdict
        .expect_err("unread");
    let Unverified::Unread(unread) = &not else {
        unreachable!("{not:?}")
    };
    assert!(unread.last_reads().is_some(), "{not:?}");
}

#[tokio::test(start_paused = true)]
async fn a_stopped_app_s_process_reads_the_same_at_its_last_two_looks() {
    let still = StandIn::new();
    let asked = Asked::of("SIM-1", DeviceKind::Simulator, APP, None);
    let read = stopped_with(&asked, &still).await;
    let not = read.verdict.expect_err("still running");
    assert_eq!(read_of(&not), Some(&ReadValue::flag(true)));
    assert_eq!(not.whose(), Some(Cause::Device));
    assert!(read.took >= crate::looked::BOUND);
}
