//! The Android table through the looking: how long each answer is looked
//! for, and what the process says before a cause is named.

use std::time::Duration;

use serde_json::json;
use smix_error::FailureCode;
use smix_runner_wire::{ReadOutcome, ReadValue, Window, Windows};
use smix_simctl::registry::DeviceKind;

use super::super::{Asked, Drew, LaunchRead, launched_with};
use super::{APP, LAUNCHER, OTHER, StandIn, resumed, resumed_in_task, resumed_null, runner};

async fn read_of(stand_in: &StandIn, drew: Drew, with_runner: bool) -> LaunchRead {
    read_front(stand_in, drew, with_runner, APP).await
}

async fn read_front(stand_in: &StandIn, drew: Drew, with_runner: bool, front: &str) -> LaunchRead {
    let client = runner();
    let asked = Asked::of(
        "emulator-6554",
        DeviceKind::Emulator,
        APP,
        with_runner.then_some(&client),
    )
    .in_front(front)
    .drew(drew);
    launched_with(&asked, stand_in).await
}

fn outcome(read: &LaunchRead) -> Option<ReadOutcome> {
    read.verdict.as_ref().err().map(|not| not.read_outcome())
}

fn showing(dump: impl Fn(Duration) -> String + Send + Sync + 'static) -> StandIn {
    StandIn {
        dump: Box::new(move |at| Ok(dump(at))),
        windows: Box::new(|_| Ok(Windows::default())),
        ..StandIn::new()
    }
}

#[tokio::test(start_paused = true)]
async fn row_1_a_dump_or_window_list_that_was_not_read_is_unread_at_once() {
    let no_dump = StandIn {
        dump: Box::new(|_| Err("adb: device offline".into())),
        ..StandIn::new()
    };
    let no_windows = StandIn {
        windows: Box::new(|_| Err("connection refused".into())),
        ..StandIn::new()
    };
    for stand_in in [&no_dump, &no_windows] {
        let read = read_of(stand_in, Drew::Drawn, true).await;
        assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
        assert_eq!(read.took, Duration::ZERO);
    }
}

#[tokio::test(start_paused = true)]
async fn rows_2_and_3_a_dump_with_no_line_one_not_read_or_two_lines_is_unread_at_once() {
    let two = format!("{}{}", resumed(APP), resumed(OTHER));
    for dump in [
        "Display #0\n".to_owned(),
        "  ResumedActivity: ActivityRecord{91f u0 nothing}\n".to_owned(),
        two,
    ] {
        let stand_in = showing(move |_| dump.clone());
        let read = read_of(&stand_in, Drew::Drawn, true).await;
        assert_eq!(outcome(&read), Some(ReadOutcome::Unread), "{read:?}");
        assert_eq!(read.took, Duration::ZERO);
    }
}

#[tokio::test(start_paused = true)]
async fn row_4_the_app_resumed_for_another_user_is_unread() {
    let stand_in = StandIn {
        dump: Box::new(|_| Ok(resumed(APP).replace(" u0 ", " u10 "))),
        ..StandIn::new()
    };
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
    assert!(read.verdict.unwrap_err().why().contains("user 10"));
}

#[tokio::test(start_paused = true)]
async fn row_4_a_user_in_front_that_was_not_read_is_unread_with_why() {
    let stand_in = StandIn {
        user: Err("adb: device offline".into()),
        ..StandIn::new()
    };
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    let not = read.verdict.expect_err("unread");
    assert_eq!(not.read_outcome(), ReadOutcome::Unread);
    assert!(not.why().contains("adb: device offline"), "{}", not.why());
}

#[tokio::test(start_paused = true)]
async fn row_5_the_app_resumed_with_its_window_is_in_front_at_once_with_a_runner() {
    let stand_in = StandIn::new();
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    assert_eq!(read.verdict, Ok(()));
    assert!(read.read_once);
    assert_eq!(read.took, Duration::ZERO);
    assert_eq!(read.running.as_deref(), Some(APP));
    assert_eq!(read.front.as_deref(), Some(APP));
    assert_eq!(
        read.read_through,
        ["adb dumpsys activity", "the runner's window list"]
    );
    assert_eq!(stand_in.count("current-user"), 1);
}

#[tokio::test(start_paused = true)]
async fn row_5_without_a_runner_the_app_resumed_is_in_front_once_it_held_half_a_second() {
    let read = read_of(&StandIn::new(), Drew::Drawn, false).await;
    assert_eq!(read.verdict, Ok(()));
    assert!(!read.read_once);
    assert_eq!(read.took, Duration::from_millis(500));
    assert_eq!(read.read_through, ["adb dumpsys activity"]);
}

#[tokio::test(start_paused = true)]
async fn row_5_the_app_resumed_and_its_window_never_readable_is_unread_at_twenty_seconds() {
    let stand_in = showing(|_| resumed(APP));
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
    assert!(read.took >= Duration::from_secs(20), "{:?}", read.took);
    assert!(
        read.verdict
            .unwrap_err()
            .why()
            .contains("no readable window")
    );
}

const PERMISSION: &str = "com.google.android.permissioncontroller";

/// Another app in its own task, with a process of the app run for the
/// launch's user: the app is behind it.
fn behind(dump: impl Fn(Duration) -> String + Send + Sync + 'static) -> StandIn {
    StandIn {
        pids: Box::new(|_, _| Ok(vec![4242])),
        ..showing(dump)
    }
}

/// Row 7: a package resumed in a task the dump names no owner of is unread.
#[tokio::test(start_paused = true)]
async fn row_7_another_package_resumed_is_unread_while_its_task_s_owner_is_not_read() {
    for package in [PERMISSION, OTHER] {
        let stand_in = showing(move |_| resumed(package));
        let read = read_of(&stand_in, Drew::Drawn, true).await;
        let not = read.verdict.expect_err(package);
        assert_eq!(not.read_outcome(), ReadOutcome::Unread, "{package}");
        assert!(
            not.why().contains("whether it runs in a task of"),
            "{}",
            not.why()
        );
        assert_eq!(read.over, None);
        assert_eq!(read.front.as_deref(), Some(package));
    }
}

#[tokio::test(start_paused = true)]
async fn row_6_a_permission_dialog_in_the_apps_task_is_matched_with_what_is_over_it() {
    for with_runner in [true, false] {
        let stand_in = showing(|_| resumed_in_task(PERMISSION, 23, APP));
        let read = read_of(&stand_in, Drew::Drawn, with_runner).await;
        assert_eq!(read.verdict, Ok(()), "runner: {with_runner}");
        assert_eq!(read.over.as_deref(), Some(PERMISSION));
        assert_eq!(read.running.as_deref(), Some(APP));
    }
}

/// Row 8: another app's own task, held for 2 s after the launch drew,
/// differs.
#[tokio::test(start_paused = true)]
async fn row_8_another_apps_task_for_two_seconds_after_the_draw_is_not_in_front() {
    let stand_in = behind(|_| resumed_in_task(OTHER, 24, OTHER));
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    assert_eq!(read.took, Duration::from_secs(2));
    let not = read.verdict.expect_err("differs");
    assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
    assert_eq!(
        not.whose(),
        Some(FailureCode::AppNotInForeground.usual_cause())
    );
    let crate::looked::Unverified::Differs(differs) = &not else {
        unreachable!()
    };
    assert_eq!(differs.read(), &ReadValue::of(json!({ "resumed": OTHER })));
    assert!(
        not.why()
            .contains("has been resumed for 2 s after the launch drew"),
        "{}",
        not.why()
    );
    assert_eq!(read.over, None);
    assert_eq!(read.front.as_deref(), Some(OTHER));
}

#[tokio::test(start_paused = true)]
async fn row_8_another_apps_task_that_changes_package_restarts_the_two_seconds() {
    let stand_in = behind(|at| {
        if at < Duration::from_millis(1500) {
            resumed_in_task(LAUNCHER, 20, LAUNCHER)
        } else {
            resumed_in_task(OTHER, 24, OTHER)
        }
    });
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    assert_eq!(read.took, Duration::from_millis(3500));
    let not = read.verdict.expect_err("differs");
    assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
    assert!(not.why().contains(OTHER), "{}", not.why());
}

/// Not drawn, the 2 s do not end the looking: the 20 s bound does, and
/// the same app at the last two looks differs.
#[tokio::test(start_paused = true)]
async fn row_8_a_launch_not_drawn_is_judged_at_the_twenty_second_bound() {
    let stand_in = behind(|_| resumed_in_task(OTHER, 24, OTHER));
    let read = read_of(&stand_in, Drew::NotConfirmed, true).await;
    assert!(read.took >= Duration::from_secs(20), "{:?}", read.took);
    let not = read.verdict.expect_err("differs");
    assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
    assert_eq!(
        not.whose(),
        Some(FailureCode::AppNotInForeground.usual_cause())
    );
}

/// After a known draw another app held for 2 s ends the looking. With the
/// owner of its task not read this is row 7, so the answer is unread at
/// 2 s.
#[tokio::test(start_paused = true)]
async fn after_a_draw_another_app_for_two_seconds_ends_the_looking() {
    let stand_in = showing(|_| resumed(OTHER));
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    assert_eq!(read.took, Duration::from_secs(2));
    let not = read.verdict.expect_err("unread");
    assert_eq!(not.read_outcome(), ReadOutcome::Unread);
    assert!(not.why().contains(OTHER), "{}", not.why());
}

#[tokio::test(start_paused = true)]
async fn a_launch_not_drawn_does_not_end_at_two_seconds_with_the_launcher_resumed() {
    let stand_in = StandIn {
        dump: Box::new(|at| {
            Ok(resumed(if at < Duration::from_secs(3) {
                LAUNCHER
            } else {
                APP
            }))
        }),
        ..StandIn::new()
    };
    let read = read_of(&stand_in, Drew::NotConfirmed, true).await;
    assert_eq!(read.verdict, Ok(()));
    assert_eq!(read.took, Duration::from_secs(3));
}

#[tokio::test(start_paused = true)]
async fn another_package_that_changes_restarts_the_two_seconds() {
    let stand_in = showing(|at| {
        resumed(if at < Duration::from_millis(1500) {
            LAUNCHER
        } else {
            OTHER
        })
    });
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    assert_eq!(read.took, Duration::from_millis(3500));
}

#[tokio::test(start_paused = true)]
async fn a_screen_still_changing_at_twenty_seconds_is_unread_with_its_last_two_reads() {
    let stand_in = showing(|at| {
        if (at.as_millis() / 50) % 2 == 0 {
            resumed(LAUNCHER)
        } else {
            resumed_null()
        }
    });
    let read = read_of(&stand_in, Drew::NotConfirmed, true).await;
    let not = read.verdict.expect_err("unread");
    assert_eq!(not.read_outcome(), ReadOutcome::Unread);
    let crate::looked::Unverified::Unread(unread) = &not else {
        unreachable!()
    };
    assert!(unread.last_reads().is_some(), "{not:?}");
    assert!(read.took >= Duration::from_secs(20));
}

/// Row 9: no activity resumed at the last two looks differs; the process
/// says behind or not running.
fn none_resumed() -> StandIn {
    showing(|_| resumed_null())
}

#[tokio::test(start_paused = true)]
async fn row_9_none_resumed_with_a_process_of_the_user_is_not_in_front() {
    let stand_in = StandIn {
        pids: Box::new(|_, _| Ok(vec![4242])),
        ..none_resumed()
    };
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    let not = read.verdict.expect_err("differs");
    assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
    assert_eq!(
        not.whose(),
        Some(FailureCode::AppNotInForeground.usual_cause())
    );
    let crate::looked::Unverified::Differs(differs) = &not else {
        unreachable!()
    };
    assert_eq!(differs.read(), &ReadValue::of(json!({ "resumed": null })));
    assert!(stand_in.names().contains(&"user of 4242".to_owned()));
    assert_eq!(read.running.as_deref(), Some(APP));
    assert!(read.took >= Duration::from_secs(20), "{:?}", read.took);
}

#[tokio::test(start_paused = true)]
async fn row_9_a_process_of_the_app_handed_over_to_is_not_said_of_the_launched_one() {
    let stand_in = StandIn {
        pids: Box::new(|app, _| Ok(if app == OTHER { vec![4242] } else { Vec::new() })),
        ..none_resumed()
    };
    let read = read_front(&stand_in, Drew::Drawn, true, OTHER).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Differs));
    assert_eq!(read.running, None);
}

#[tokio::test(start_paused = true)]
async fn row_9_a_process_with_the_user_in_front_not_read_is_unread_with_why() {
    let stand_in = StandIn {
        pids: Box::new(|_, _| Ok(vec![4242])),
        user: Err("adb: device offline".into()),
        ..none_resumed()
    };
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    let not = read.verdict.expect_err("unread");
    assert_eq!(not.read_outcome(), ReadOutcome::Unread);
    assert!(not.why().contains("adb: device offline"), "{}", not.why());
    assert_eq!(read.running.as_deref(), Some(APP));
}

#[tokio::test(start_paused = true)]
async fn row_9_a_process_run_for_another_user_is_unread() {
    let stand_in = StandIn {
        pids: Box::new(|_, _| Ok(vec![4242])),
        user_of: Ok(Some(10)),
        ..none_resumed()
    };
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
}

#[tokio::test(start_paused = true)]
async fn row_9_no_process_of_any_name_of_the_package_is_not_running() {
    let read = read_of(&none_resumed(), Drew::Drawn, true).await;
    let not = read.verdict.expect_err("differs");
    assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
    assert_eq!(not.whose(), Some(FailureCode::AppNotRunning.usual_cause()));
}

#[tokio::test(start_paused = true)]
async fn row_9_no_process_of_its_own_name_and_one_under_another_is_unread_naming_it() {
    let stand_in = StandIn {
        names: Ok(vec![format!("{APP}:push")]),
        ..none_resumed()
    };
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    let not = read.verdict.expect_err("unread");
    assert_eq!(not.read_outcome(), ReadOutcome::Unread);
    assert!(not.why().contains(&format!("{APP}:push")), "{}", not.why());
}

#[tokio::test(start_paused = true)]
async fn row_9_with_another_app_named_in_front_its_process_is_the_one_read() {
    let stand_in = none_resumed();
    let read = read_front(&stand_in, Drew::Drawn, true, OTHER).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Differs));
    let names = stand_in.names();
    assert!(names.contains(&format!("pidof {OTHER}")), "{names:?}");
    assert!(!names.contains(&format!("pidof {APP}")), "{names:?}");
    assert!(read.verdict.unwrap_err().why().contains(OTHER));
}

#[tokio::test(start_paused = true)]
async fn row_10_system_ui_over_a_screen_with_none_resumed_is_unread_not_row_9() {
    let stand_in = StandIn {
        dump: Box::new(|_| Ok(resumed_null())),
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
    };
    let read = read_of(&stand_in, Drew::Drawn, true).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
    assert!(read.verdict.unwrap_err().why().contains("system UI"));
    assert_eq!(stand_in.count(&format!("pidof {APP}")), 0);
}
