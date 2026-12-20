use super::*;
use crate::android_bring_back::Paused;
use crate::android_foreground::Window;

const APP: &str = "dev.smix.fixture";
/// Longer than any wait these tests drive, so another app resumed never ends one.
const LONG: Duration = Duration::from_secs(5);

fn window(package: &str, kind: u64, focused: bool) -> Window {
    Window {
        kind,
        package: package.to_string(),
        readable: true,
        focused,
    }
}

fn launcher_only() -> Screen {
    Screen {
        resumed: Some(APP.to_string()),
        windows: vec![
            window("com.android.launcher3", 1, false),
            window("com.android.systemui", 3, false),
        ],
    }
}

fn listed() -> Screen {
    let mut screen = launcher_only();
    screen.windows.push(window(APP, 1, true));
    screen
}

fn elsewhere() -> Screen {
    let mut screen = listed();
    screen.resumed = Some("com.example.other".to_string());
    screen
}

/// A look at `screen`, whose dump was read whatever it names.
fn look(screen: Screen) -> Look {
    Look {
        resumed: match screen.resumed {
            Some(package) => Resumed::Named {
                package,
                activity: ".Main".into(),
                user: None,
                task: None,
            },
            None => Resumed::NoneResumed,
        },
        windows: screen.windows,
    }
}

fn exited(code: i32, stdout: &str, stderr: &str) -> std::io::Result<std::process::Output> {
    use std::os::unix::process::ExitStatusExt;
    Ok(std::process::Output {
        status: std::process::ExitStatus::from_raw(code << 8),
        stdout: stdout.into(),
        stderr: stderr.into(),
    })
}

/// The wait of a launch, with the limits it has, on a clock that moves
/// only when the wait sleeps: what it came to, and how long it took.
fn waited(mut read: impl FnMut() -> Result<Screen, String>) -> (Result<(), NotListed>, Duration) {
    let began = Instant::now();
    let clock = Paused::at(began);
    let waited = await_with(&clock, APP, WITHIN, LOOK_AGAIN, ELSEWHERE_FOR, || {
        read().map(look)
    });
    (waited, clock.now() - began)
}

#[test]
fn the_wait_ends_at_the_first_read_that_lists_the_app() {
    let mut reads = 0;
    let (waited, took) = waited(|| {
        reads += 1;
        Ok(if reads < 3 { launcher_only() } else { listed() })
    });
    assert_eq!(waited, Ok(()));
    assert_eq!(reads, 3);
    assert_eq!(took, 2 * LOOK_AGAIN);
}

#[test]
fn an_app_never_listed_is_said_with_the_windows_that_were_once_the_limit_ran_out() {
    assert_eq!(WITHIN, Duration::from_secs(20));
    let mut reads = 0;
    let (waited, took) = waited(|| {
        reads += 1;
        Ok(launcher_only())
    });
    assert_eq!(
        waited,
        Err(NotListed::NotWithin(
            "the runner's window list had no readable window of dev.smix.fixture within \
             20s of the launch: it never appeared (windows: com.android.launcher3 (an app \
             window), com.android.systemui (a system window))"
                .into()
        ))
    );
    assert_eq!(took, WITHIN);
    // a read at every look from the first to the one that began at the limit
    assert_eq!(reads, 401);
}

#[test]
fn another_app_resumed_when_the_time_is_up_is_named() {
    let clock = Paused::at(Instant::now());
    let long = LONG;
    let two_looks = |read: fn() -> Screen| {
        await_with(&clock, APP, LOOK_AGAIN, LOOK_AGAIN, long, || {
            Ok(look(read()))
        })
        .unwrap_err()
    };
    let other = two_looks(elsewhere);
    assert!(matches!(other, NotListed::NotWithin(_)), "{other:?}");
    let why = other.why();
    assert!(why.contains("com.example.other is resumed"), "{why}");
    let none = two_looks(|| Screen {
        resumed: None,
        ..listed()
    });
    assert!(matches!(none, NotListed::NotWithin(_)), "{none:?}");
    let none = none.why();
    assert!(none.contains("names no resumed app"), "{none}");
}

#[test]
fn another_app_that_stays_resumed_reads_the_same_at_its_last_two_looks() {
    assert_eq!(ELSEWHERE_FOR, Duration::from_secs(2));
    let (waited, took) = waited(|| Ok(elsewhere()));
    assert_eq!(
        waited,
        Err(NotListed::Elsewhere(
            "the platform has said com.example.other is resumed, not dev.smix.fixture, \
             for 2s since the launch, so the wait for a window of dev.smix.fixture ended \
             there (windows: com.android.launcher3 (an app window), com.android.systemui \
             (a system window), dev.smix.fixture (an app window, focused))"
                .into()
        ))
    );
    assert_eq!(took, ELSEWHERE_FOR);
}

#[test]
fn an_app_resumed_after_another_was_is_still_waited_for() {
    let mut reads = 0;
    let (waited, took) = waited(|| {
        reads += 1;
        Ok(if reads < 4 { elsewhere() } else { listed() })
    });
    assert_eq!(waited, Ok(()));
    assert_eq!(reads, 4);
    assert_eq!(took, 3 * LOOK_AGAIN);
}

#[test]
fn a_read_that_failed_ends_the_wait_with_what_failed() {
    let unanswered = "the runner did not answer /windows".to_string();
    let (waited, took) = waited(|| Err(unanswered.clone()));
    assert_eq!(waited, Err(NotListed::Unread(unanswered)));
    assert_eq!(took, Duration::ZERO);
}

#[test]
fn a_dump_that_was_not_read_is_not_a_dump_naming_nothing() {
    let named = "  ResumedActivity: ActivityRecord{27c287f u0 dev.smix.fixture/.Main t12}\n";
    let read = |dump| resumed_in(exited(0, dump, ""));
    assert_eq!(
        read(named),
        Ok(Resumed::Named {
            package: APP.into(),
            activity: ".Main".into(),
            user: Some(0),
            task: Some(12),
        })
    );
    assert_eq!(read("  ResumedActivity: null\n"), Ok(Resumed::NoneResumed));
    assert_eq!(read(""), Ok(Resumed::EmptyDump));
    assert_eq!(read("mFocusedApp=null\n"), Ok(Resumed::NoLine));
    let failed = resumed_in(exited(1, "", "error: device offline\n")).unwrap_err();
    assert!(
        failed.contains("device offline") && failed.contains("was not read"),
        "{failed}"
    );
    let stuck = std::io::Error::new(std::io::ErrorKind::TimedOut, "gave no answer within 10s");
    let unanswered = resumed_in(Err(stuck)).unwrap_err();
    assert!(
        unanswered.contains("gave no answer") && unanswered.contains("was not read"),
        "{unanswered}"
    );
}

#[test]
fn system_ui_holding_focus_is_reported_at_the_deadline() {
    let (not, took) = waited(|| {
        Ok(Screen {
            resumed: Some(APP.into()),
            windows: vec![window("com.android.systemui", 3, true)],
        })
    });
    assert_eq!(took, WITHIN);
    let not = not.unwrap_err();
    assert!(matches!(not, NotListed::SystemInFront(_)), "{not:?}");
    assert!(not.why().contains("system UI holds the focus"), "{not:?}");
}

/// Two different screens at the last two looks are said both, and neither
/// is the answer: nor is the one look there was time for.
#[test]
fn a_screen_read_two_ways_at_the_last_two_looks_is_not_judged() {
    let clock = Paused::at(Instant::now());
    let long = LONG;
    let mut reads = 0;
    let not = await_with(&clock, APP, LOOK_AGAIN, LOOK_AGAIN, long, || {
        reads += 1;
        Ok(look(if reads == 1 {
            elsewhere()
        } else {
            launcher_only()
        }))
    })
    .unwrap_err();
    assert!(matches!(not, NotListed::NotJudged(_)), "{not:?}");
    let why = not.why();
    assert!(why.contains("it never appeared"), "{why}");
    assert!(
        why.ends_with("at the look before, the platform says com.example.other is resumed"),
        "{why}"
    );
    let once = await_with(&clock, APP, Duration::ZERO, LOOK_AGAIN, long, || {
        Ok(look(elsewhere()))
    })
    .unwrap_err();
    assert!(matches!(once, NotListed::NotJudged(_)), "{once:?}");
}

/// A dump that cannot be read says nothing of the app in front, however
/// often it comes; one that names no activity does.
#[test]
fn a_dump_that_cannot_be_read_at_the_last_look_is_not_an_app_behind_another() {
    let clock = Paused::at(Instant::now());
    let long = LONG;
    let ended = |first: Resumed, then: Resumed| {
        let mut first = Some(first);
        await_with(&clock, APP, LOOK_AGAIN, LOOK_AGAIN, long, || {
            Ok(Look {
                resumed: first.take().unwrap_or_else(|| then.clone()),
                windows: listed().windows,
            })
        })
        .unwrap_err()
    };
    let mut checked = 0;
    for (resumed, said) in [
        (Resumed::EmptyDump, "gave an empty dump"),
        (
            Resumed::NoLine,
            "gave a dump with no `ResumedActivity:` line",
        ),
        (
            Resumed::Unparsed,
            "gave a `ResumedActivity:` line that names no component",
        ),
    ] {
        for first in [resumed.clone(), Resumed::NoneResumed] {
            let not = ended(first, resumed.clone());
            assert!(matches!(not, NotListed::NotJudged(_)), "{not:?}");
            assert!(not.why().contains(said), "{not:?}");
            assert!(not.why().contains("was not read"), "{not:?}");
            checked += 1;
        }
        let not = ended(resumed, Resumed::NoneResumed);
        assert!(matches!(not, NotListed::NotJudged(_)), "{not:?}");
        assert!(not.why().contains(said), "{not:?}");
        checked += 1;
    }
    assert_eq!(checked, 9);
    let none = ended(Resumed::NoneResumed, Resumed::NoneResumed);
    assert!(matches!(none, NotListed::NotWithin(_)), "{none:?}");
}

/// A `ResumedActivity:` line with nothing after it said nothing at every
/// look: the wait ends not judged at the limit, not without the app.
#[test]
fn an_empty_resumed_line_at_every_look_is_not_judged_at_the_limit() {
    let began = Instant::now();
    let clock = Paused::at(began);
    let not = await_with(&clock, APP, WITHIN, LOOK_AGAIN, ELSEWHERE_FOR, || {
        Ok(Look {
            resumed: resumed_in(exited(0, "  ResumedActivity:\n", ""))?,
            windows: listed().windows,
        })
    })
    .unwrap_err();
    assert_eq!(clock.now() - began, WITHIN);
    assert!(matches!(not, NotListed::NotJudged(_)), "{not:?}");
    assert!(not.why().contains("names no component"), "{not:?}");
}
