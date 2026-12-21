//! The iOS table: launchd for the launched app's process beside XCUITest's
//! word for the app expected in front.

use std::time::Duration;

use smix_error::FailureCode;
use smix_runner_wire::{ReadOutcome, ReadValue};
use smix_simctl::registry::DeviceKind;

use super::super::{Asked, LaunchRead, Seen, launched_with};
use super::{StandIn, runner, said};

const X: &str = "com.example.launched";
const Y: &str = "com.apple.Preferences";

async fn read_of(
    stand_in: &StandIn,
    kind: DeviceKind,
    front: &str,
    with_runner: bool,
) -> LaunchRead {
    let client = runner();
    let asked = Asked::of("SIM-1", kind, X, with_runner.then_some(&client)).in_front(front);
    launched_with(&asked, stand_in).await
}

fn outcome(read: &LaunchRead) -> Option<ReadOutcome> {
    read.verdict.as_ref().err().map(|not| not.read_outcome())
}

fn word(seen: &str) -> StandIn {
    StandIn {
        seen: (Duration::from_millis(200), said(seen, None)),
        ..StandIn::new()
    }
}

#[tokio::test(start_paused = true)]
async fn a_process_and_xcuitest_seeing_it_in_front_is_in_front_read_once() {
    let read = read_of(&word("running-foreground"), DeviceKind::Simulator, X, true).await;
    assert_eq!(read.verdict, Ok(()));
    assert!(read.read_once);
    assert_eq!(read.running.as_deref(), Some(X));
    assert_eq!(read.front.as_deref(), Some(X));
    assert_eq!(read.read_through, ["the simulator's launchd", "XCUITest"]);
}

#[tokio::test(start_paused = true)]
async fn no_process_at_the_last_look_is_an_app_not_running_whatever_xcuitest_said() {
    for seen in ["running-foreground", "not-running"] {
        let stand_in = StandIn {
            process: Box::new(|_, _| Ok(false)),
            ..word(seen)
        };
        let read = read_of(&stand_in, DeviceKind::Simulator, X, true).await;
        let not = read.verdict.expect_err(seen);
        assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{seen}: {not:?}");
        assert_eq!(not.whose(), Some(FailureCode::AppNotRunning.usual_cause()));
        assert_eq!(read.running, None);
    }
}

fn assert_in_the_background(read: &LaunchRead, of: &str) {
    let not = read.verdict.as_ref().expect_err("differs");
    assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
    assert_eq!(
        not.whose(),
        Some(FailureCode::AppNotInForeground.usual_cause())
    );
    let crate::looked::Unverified::Differs(differs) = not else {
        unreachable!()
    };
    assert_eq!(differs.read(), &ReadValue::word("running-background"));
    assert!(not.why().contains(of), "{}", not.why());
}

/// An app under a system alert reads `running-foreground`, so
/// `running-background` is an app not in front.
#[tokio::test(start_paused = true)]
async fn a_process_seen_in_the_background_is_not_in_front() {
    let read = read_of(&word("running-background"), DeviceKind::Simulator, X, true).await;
    assert_in_the_background(&read, X);
    assert_eq!(read.running.as_deref(), Some(X));
    assert_eq!(read.front, None);
}

#[tokio::test(start_paused = true)]
async fn another_app_named_in_front_seen_in_the_background_is_not_in_front() {
    let stand_in = front_says("running-background", Some(Y), true, true);
    let read = read_of(&stand_in, DeviceKind::Simulator, Y, true).await;
    assert_in_the_background(&read, Y);
}

#[tokio::test(start_paused = true)]
async fn a_process_xcuitest_sees_as_not_running_or_unknown_is_unread() {
    for seen in ["not-running", "unknown"] {
        let read = read_of(&word(seen), DeviceKind::Simulator, X, true).await;
        assert_eq!(outcome(&read), Some(ReadOutcome::Unread), "{seen}");
        assert_eq!(read.running.as_deref(), Some(X), "{seen}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_process_with_xcuitest_not_asked_is_unread_and_keeps_what_launchd_read() {
    let not_asked = StandIn {
        seen: (Duration::ZERO, Seen::NotAsked("an older runner".into())),
        ..StandIn::new()
    };
    for (stand_in, with_runner) in [(&StandIn::new(), false), (&not_asked, true)] {
        let read = read_of(stand_in, DeviceKind::Simulator, X, with_runner).await;
        let not = read.verdict.expect_err("unread");
        assert_eq!(not.read_outcome(), ReadOutcome::Unread);
        assert!(not.why().contains("has a process"), "{}", not.why());
        assert_eq!(read.running.as_deref(), Some(X));
        assert_eq!(read.read_through, ["the simulator's launchd"]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_launchd_read_that_failed_is_unread() {
    let stand_in = StandIn {
        process: Box::new(|_, _| Err("simctl spawn failed".into())),
        ..word("running-foreground")
    };
    let read = read_of(&stand_in, DeviceKind::Simulator, X, true).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
}

/// Alive at 0.5 s, gone at 1 s, and XCUITest says `not-running` at 5 s:
/// launchd is looked at again after both, and the app has no process.
#[tokio::test(start_paused = true)]
async fn an_app_alive_at_half_a_second_and_gone_by_the_answer_is_not_running() {
    let stand_in = StandIn {
        process: Box::new(|_, at| Ok(at < Duration::from_secs(1))),
        seen: (Duration::from_secs(5), said("not-running", None)),
        ..StandIn::new()
    };
    let read = read_of(&stand_in, DeviceKind::Simulator, X, true).await;
    let not = read.verdict.expect_err("differs");
    assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
    assert_eq!(not.whose(), Some(FailureCode::AppNotRunning.usual_cause()));
}

/// The two reads run at the same time, and launchd is looked at once more
/// after the later one: the time is the longer read plus that look.
#[tokio::test(start_paused = true)]
async fn the_two_reads_run_together_and_the_recheck_comes_after_both() {
    let stand_in = StandIn {
        process_takes: Duration::from_millis(50),
        seen: (
            Duration::from_millis(1000),
            said("running-foreground", None),
        ),
        ..StandIn::new()
    };
    let read = read_of(&stand_in, DeviceKind::Simulator, X, true).await;
    assert_eq!(read.verdict, Ok(()));
    // launchd stays from 0 to 650 ms; XCUITest answers at 1000; one more look of 50
    assert_eq!(read.took, Duration::from_millis(1050));
    let calls = stand_in.calls.lock().unwrap().clone();
    assert_eq!(calls[0].0, format!("launchd {X}"));
    assert_eq!(
        calls[1],
        (format!("xcuitest {X} front None"), Duration::ZERO)
    );
    let answered = calls
        .iter()
        .position(|(c, _)| c == "xcuitest answered")
        .unwrap();
    assert_eq!(calls[answered].1, Duration::from_millis(1000));
    assert_eq!(
        calls[answered + 1..],
        [(format!("launchd {X}"), Duration::from_millis(1000))],
        "{calls:?}"
    );
    let stayed = calls[..answered]
        .iter()
        .filter(|(c, _)| c.starts_with("launchd"))
        .count();
    assert_eq!(stayed, 5, "looks at 0, 150, 300, 450, 600 ms: {calls:?}");
}

fn front_says(seen: &str, of: Option<&str>, x_alive: bool, y_alive: bool) -> StandIn {
    StandIn {
        process: Box::new(move |app, _| Ok(if app == X { x_alive } else { y_alive })),
        seen: (Duration::from_millis(200), said(seen, of)),
        ..StandIn::new()
    }
}

#[tokio::test(start_paused = true)]
async fn another_app_named_in_front_is_asked_about_and_in_front_when_x_has_exited() {
    let stand_in = front_says("running-foreground", Some(Y), false, true);
    let read = read_of(&stand_in, DeviceKind::Simulator, Y, true).await;
    assert_eq!(read.verdict, Ok(()));
    assert_eq!(read.front.as_deref(), Some(Y));
    assert_eq!(read.running, None, "X's process was read gone");
    assert!(
        stand_in
            .names()
            .contains(&format!("xcuitest {X} front Some(\"{Y}\")"))
    );
}

#[tokio::test(start_paused = true)]
async fn another_app_in_front_is_in_front_when_x_s_process_was_not_read() {
    let stand_in = StandIn {
        process: Box::new(|_, _| Err("simctl spawn failed".into())),
        ..front_says("running-foreground", Some(Y), false, false)
    };
    let read = read_of(&stand_in, DeviceKind::Simulator, Y, true).await;
    assert_eq!(read.verdict, Ok(()));
}

#[tokio::test(start_paused = true)]
async fn another_app_never_in_front_and_without_a_process_is_not_running() {
    let stand_in = front_says("not-running", Some(Y), true, false);
    let read = read_of(&stand_in, DeviceKind::Simulator, Y, true).await;
    let not = read.verdict.expect_err("differs");
    assert_eq!(not.read_outcome(), ReadOutcome::Differs, "{not:?}");
    assert_eq!(not.whose(), Some(FailureCode::AppNotRunning.usual_cause()));
    assert!(not.why().contains(Y), "about Y, not X: {}", not.why());
    assert_eq!(stand_in.count(&format!("launchd {Y}")), 1);
}

#[tokio::test(start_paused = true)]
async fn another_app_xcuitest_sees_not_running_with_a_process_of_its_own_is_unread() {
    let stand_in = front_says("not-running", Some(Y), false, true);
    let read = read_of(&stand_in, DeviceKind::Simulator, Y, true).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
}

#[tokio::test(start_paused = true)]
async fn another_app_unknown_or_not_asked_is_unread_even_when_x_has_exited() {
    let unknown = front_says("unknown", Some(Y), false, false);
    let not_asked = StandIn {
        process: Box::new(|_, _| Ok(false)),
        seen: (Duration::ZERO, Seen::NotAsked("transport".into())),
        ..StandIn::new()
    };
    for stand_in in [&unknown, &not_asked] {
        let read = read_of(stand_in, DeviceKind::Simulator, Y, true).await;
        assert_eq!(outcome(&read), Some(ReadOutcome::Unread), "{read:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_answer_that_does_not_say_whose_word_it_is_or_names_another_is_unread() {
    for of in [None, Some(X)] {
        let stand_in = front_says("running-foreground", of, true, true);
        let read = read_of(&stand_in, DeviceKind::Simulator, Y, true).await;
        assert_eq!(outcome(&read), Some(ReadOutcome::Unread), "{of:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_phone_is_judged_by_xcuitest_alone_and_in_the_background_is_not_in_front() {
    let phone = word("running-foreground");
    let read = read_of(&phone, DeviceKind::PhysicalIos, X, true).await;
    assert_eq!(read.verdict, Ok(()));
    assert_eq!(read.read_through, ["XCUITest"]);
    assert!(!phone.names().iter().any(|c| c.starts_with("launchd")));
    let read = read_of(
        &word("running-background"),
        DeviceKind::PhysicalIos,
        X,
        true,
    )
    .await;
    assert_in_the_background(&read, X);
    for seen in ["not-running", "unknown"] {
        let read = read_of(&word(seen), DeviceKind::PhysicalIos, X, true).await;
        assert_eq!(outcome(&read), Some(ReadOutcome::Unread), "{seen}");
    }
    let read = read_of(&StandIn::new(), DeviceKind::PhysicalIos, X, false).await;
    assert_eq!(outcome(&read), Some(ReadOutcome::Unread));
}
