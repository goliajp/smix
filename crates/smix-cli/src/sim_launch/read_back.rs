//! How `smix sim launch` reads the app it started as running.

use smix_adb::{AdbClient, AdbError, Resumed};
use smix_capsule::android_app_window::NotListed;
use smix_driver::looked::Unverified;
use smix_error::{Cause, FailureCode};
use smix_runner_wire::ReadValue;
use smix_simctl::SimctlClient;
use smix_simctl::registry::DeviceKind;

use crate::front::{not_in_front, now_resumed, package, resumed_otherwise, said_resumed};
use crate::outcome::looked::{self, AtDeadline};

/// Read the app as running, before the launch is said. An app can be
/// listed and crash, or be resumed and hand over to another activity, so
/// only one read so at every look for a span on end is running.
///
/// On Android with a runner up for the device this waits until the
/// runner's window list has the app: `am start -W` returns at the first
/// frame, tens to hundreds of milliseconds before the accessibility
/// window list shows the window, and a screen read in between finds the
/// launcher.
///
/// With it how long the looks took, for the reads made through
/// [`looked::until_it_stays`].
pub(super) async fn read_back(
    device: &str,
    kind: DeviceKind,
    id: &str,
    app: &str,
) -> (
    Result<&'static str, Unverified>,
    Option<std::time::Duration>,
) {
    match kind {
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {}
        DeviceKind::Simulator => {
            let simctl = &SimctlClient::new();
            let look = || async move { simctl.app_is_running(id, app).await };
            let (read, took) = looked::last_two(looked::until_it_stays(look, |is| *is).await);
            return (listed_says(read.map_err(|e| e.to_string()), app, id), took);
        }
        DeviceKind::PhysicalIos => {
            let not = Unverified::unread(crate::sim_read_back::NO_PHONE_READ);
            return (Err(not), None);
        }
    }
    window_listed(device, id, app).await
}

/// [`read_back`] on Android: the runner's window list when a runner is up,
/// the activity manager's resumed activity otherwise.
async fn window_listed(
    device: &str,
    id: &str,
    app: &str,
) -> (
    Result<&'static str, Unverified>,
    Option<std::time::Duration>,
) {
    let port = match crate::runner_target::recorded_runner_port(device) {
        Ok(port) => port,
        Err(e) => {
            let not = Unverified::unread(format!(
                "whether a runner is up for the device could not be read: {e}"
            ));
            return (Err(not), None);
        }
    };
    let Some(port) = port else {
        // the activity manager names the app as resumed a moment after the start
        let adb = &AdbClient::new();
        let look = || async move { adb.resumed(id).await };
        let is_the_app =
            |resumed: &Resumed| matches!(resumed, Resumed::Named { package, .. } if package == app);
        let (read, took) = looked::last_two(looked::until_it_stays(look, is_the_app).await);
        let said = match resumed_says(read, app) {
            Ok(through) => Ok(through),
            Err(not) => Err(not_in_front(adb, id, app, not).await),
        };
        return (said, took);
    };
    window_list_says(id, app, port).await
}

/// What `readThrough` says of the runner's window list.
pub(crate) const RUNNER_WINDOW_LIST: &str = "the runner's window list";

/// The runner's window list, waited on until it has the app, with how long
/// the wait looked: every ending of it has the time, also one that judged
/// nothing. Only a look that failed has none, as in [`looked::last_two`].
async fn window_list_says(
    id: &str,
    app: &str,
    port: u16,
) -> (
    Result<&'static str, Unverified>,
    Option<std::time::Duration>,
) {
    let (serial, name) = (id.to_string(), app.to_string());
    let waited = tokio::task::spawn_blocking(move || {
        let began = std::time::Instant::now();
        let listed = smix_capsule::android_app_window::await_listed(&serial, port, &name);
        (listed, began.elapsed())
    })
    .await;
    let (listed, took) = match waited {
        Ok(waited) => waited,
        Err(e) => {
            let not = Unverified::unread(format!("the wait for the app's window ended early: {e}"));
            return (Err(not), None);
        }
    };
    let no_window_of_it = matches!(
        listed,
        Err(NotListed::Elsewhere(_) | NotListed::NotWithin(_))
    );
    match waited_says(listed, took) {
        (Err(not), took) if no_window_of_it => {
            let not = not_in_front(&AdbClient::new(), id, app, not).await;
            (Err(not), took)
        }
        said => said,
    }
}

/// What the wait for the app's window came to, and the time it looked.
fn waited_says(
    listed: Result<(), NotListed>,
    took: std::time::Duration,
) -> (
    Result<&'static str, Unverified>,
    Option<std::time::Duration>,
) {
    match listed {
        Ok(()) => (Ok(RUNNER_WINDOW_LIST), Some(took)),
        Err(NotListed::Unread(why)) => (Err(Unverified::unread(why)), None),
        Err(NotListed::NotJudged(why)) => (Err(Unverified::unread(why)), Some(took)),
        Err(NotListed::SystemInFront(why)) => (Err(system_in_front(why)), Some(took)),
        Err(NotListed::Elsewhere(why) | NotListed::NotWithin(why)) => {
            (Err(no_window(why)), Some(took))
        }
    }
}

fn system_in_front(why: String) -> Unverified {
    Unverified::differs(Cause::Device, ReadValue::flag(false), why)
}

fn no_window(why: String) -> Unverified {
    Unverified::differs(
        FailureCode::AppNotInForeground.usual_cause(),
        ReadValue::flag(false),
        why,
    )
}

/// What the looks at the simulator's launchd say about a launch.
fn listed_says(
    read: Result<((bool, looked::Stayed), Option<bool>), String>,
    app: &str,
    id: &str,
) -> Result<&'static str, Unverified> {
    const LIST: &str = "the simulator's launchd";
    let ((is, stayed), previous) =
        read.map_err(|e| Unverified::unread(format!("the read back failed: {e}")))?;
    let words = |at: AtDeadline<'_, bool>| match stayed {
        looked::Stayed::Lost(lost) => looked::and_did_not_stay(
            format_args!("{app} had a process on {id} ({LIST})"),
            lost,
            match at {
                AtDeadline::Same | AtDeadline::OneLook => "it has none".to_owned(),
                AtDeadline::Changed(_) => looked::read_before_then("running", "without a process"),
            },
        ),
        looked::Stayed::Stayed | looked::Stayed::Never => {
            looked::for_the_bound(format_args!("{app} has no process on {id} ({LIST}),"))
        }
    };
    match stayed {
        looked::Stayed::Stayed => Ok(LIST),
        looked::Stayed::Lost(_) | looked::Stayed::Never => Err(Unverified::at_the_deadline(
            (&is, previous.as_ref()),
            FailureCode::AppNotRunning.usual_cause(),
            |is| ReadValue::flag(*is),
            words,
            |a, b| a == b,
        )),
    }
}

/// What the looks at the activity manager's resumed activity say about a
/// launch on a device with no runner to ask.
fn resumed_says(
    read: Result<((Resumed, looked::Stayed), Option<Resumed>), AdbError>,
    app: &str,
) -> Result<&'static str, Unverified> {
    use looked::Stayed;
    const UNREAD: &str = "(no runner is up for the device, so its window list was not read)";
    let ((now, stayed), previous) =
        read.map_err(|e| Unverified::unread(format!("the read back failed: {e}")))?;
    let otherwise = |words: &dyn Fn(AtDeadline<'_, Resumed>) -> String| {
        Err(resumed_otherwise(
            (&now, previous.as_ref()),
            "resumed",
            words,
        ))
    };
    match stayed {
        Stayed::Stayed => Ok("adb dumpsys activity"),
        Stayed::Lost(lost) => otherwise(&|at| {
            looked::and_did_not_stay(
                format_args!("adb dumpsys activity said {app} was resumed"),
                lost,
                format_args!("{} {UNREAD}", now_resumed(&now, at)),
            )
        }),
        Stayed::Never => otherwise(&|at| {
            let said = said_resumed(&now, app, at);
            looked::for_the_bound(match (package(&now), at) {
                (Some(_), AtDeadline::Same | AtDeadline::OneLook) => {
                    format!("adb dumpsys activity {said} {UNREAD},")
                }
                (Some(_), AtDeadline::Changed(_)) | (None, _) => {
                    format!("{app} was started and adb dumpsys activity {said} {UNREAD},")
                }
            })
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use looked::Stayed;
    use serde_json::json;
    use smix_runner_wire::ReadOutcome;

    const APP: &str = "dev.smix.fixture";
    const OTHER: &str = "com.example.other";
    const NO_RUNNER: &str = "(no runner is up for the device, so its window list was not read)";

    fn resumed(package: &str) -> Resumed {
        Resumed::Named {
            package: package.into(),
            activity: ".Main".into(),
            user: None,
            task: None,
        }
    }

    /// What one app in front at the last two looks came to.
    fn twice(now: Resumed, stayed: Stayed) -> Result<&'static str, Unverified> {
        resumed_says(Ok(((now.clone(), stayed), Some(now))), APP)
    }

    #[test]
    fn without_a_runner_the_resumed_activity_is_what_is_read() {
        use ReadOutcome::{Differs, Unread};
        assert_eq!(
            twice(resumed(APP), Stayed::Stayed),
            Ok("adb dumpsys activity")
        );
        let none = format!(
            "{APP} was started and adb dumpsys activity names no resumed activity {NO_RUNNER}, after looking until the 3 s bound"
        );
        let cases = [
            (Resumed::NoneResumed, Differs, none.clone()),
            (
                Resumed::EmptyDump,
                Unread,
                none.replace("names no resumed activity", "gave an empty dump"),
            ),
            (
                Resumed::NoLine,
                Unread,
                none.replace(
                    "names no resumed activity",
                    "gave a dump with no `ResumedActivity:` line",
                ),
            ),
            (
                Resumed::Unparsed,
                Unread,
                none.replace(
                    "names no resumed activity",
                    "gave a `ResumedActivity:` line that names no component smix can read",
                ),
            ),
            (
                resumed(OTHER),
                Differs,
                format!(
                    "adb dumpsys activity says {OTHER} is resumed, not {APP} {NO_RUNNER}, after looking until the 3 s bound"
                ),
            ),
        ];
        let mut checked = 1;
        for (now, outcome, why) in cases {
            let not = twice(now, Stayed::Never).unwrap_err();
            assert_eq!(not.read_outcome(), outcome, "{not:?}");
            assert_eq!(not.why(), why);
            checked += 1;
        }
        let not = resumed_says(Err(AdbError::CannotStart("offline".into())), APP).unwrap_err();
        assert_eq!(not.read_outcome(), Unread);
        assert_eq!(not.why(), "the read back failed: offline");
        assert_eq!(checked + 1, 7);
    }

    /// A `ResumedActivity:` line with nothing after it said nothing: the
    /// launch is unread, not an app missing from the front.
    #[test]
    fn an_empty_resumed_line_leaves_the_launch_unread() {
        let empty = smix_adb::parse_resumed("  ResumedActivity:");
        let not = twice(empty, Stayed::Never).unwrap_err();
        assert_eq!(not.read_outcome(), ReadOutcome::Unread, "{not:?}");
        assert!(
            not.why().contains("names no component smix can read"),
            "{not:?}"
        );
    }

    #[test]
    fn an_app_that_was_read_and_lost_is_said_with_what_is_read_now() {
        use ReadOutcome::{Differs, Unread};
        let prefix = "adb dumpsys activity said dev.smix.fixture was resumed and it did not stay so for 0.5 s on end";
        let cases = [
            (
                resumed(OTHER),
                1,
                Differs,
                format!(
                    "{prefix} (once in the 3 s it was looked for): {OTHER} is resumed {NO_RUNNER}"
                ),
            ),
            (
                Resumed::NoneResumed,
                2,
                Differs,
                format!(
                    "{prefix} (2 times in the 3 s it was looked for): it names no resumed activity {NO_RUNNER}"
                ),
            ),
            (
                Resumed::NoLine,
                2,
                Unread,
                format!(
                    "{prefix} (2 times in the 3 s it was looked for): its dump has no `ResumedActivity:` line {NO_RUNNER}"
                ),
            ),
            (
                Resumed::Unparsed,
                2,
                Unread,
                format!(
                    "{prefix} (2 times in the 3 s it was looked for): its `ResumedActivity:` line names no component smix can read {NO_RUNNER}"
                ),
            ),
        ];
        let mut checked = 0;
        for (now, times, outcome, why) in cases {
            let not = twice(now, Stayed::Lost(times)).unwrap_err();
            assert_eq!(not.read_outcome(), outcome, "{not:?}");
            assert_eq!(not.why(), why);
            checked += 1;
        }
        assert_eq!(checked, 4);
    }

    /// A wait that ran its whole time says how long it looked, whatever it
    /// came to; a look that failed ended it and has no time.
    #[test]
    fn a_wait_that_ran_out_says_how_long_it_looked_and_a_failed_look_does_not() {
        use ReadOutcome::{Differs, Unread};
        let took = std::time::Duration::from_secs(20);
        let words = || "why".to_string();
        let mut checked = 0;
        for (not, outcome, time) in [
            (NotListed::Unread(words()), Unread, None),
            (NotListed::NotJudged(words()), Unread, Some(took)),
            (NotListed::SystemInFront(words()), Differs, Some(took)),
            (NotListed::Elsewhere(words()), Differs, Some(took)),
            (NotListed::NotWithin(words()), Differs, Some(took)),
        ] {
            let (said, looked) = waited_says(Err(not.clone()), took);
            let said = said.unwrap_err();
            assert_eq!(
                (said.read_outcome(), said.why()),
                (outcome, "why"),
                "{not:?}"
            );
            assert_eq!(looked, time, "{not:?}");
            checked += 1;
        }
        assert_eq!(checked, 5);
        assert_eq!(
            waited_says(Ok(()), took),
            (Ok(RUNNER_WINDOW_LIST), Some(took))
        );
    }

    #[test]
    fn launchd_says_whether_it_read_an_app_process() {
        use ReadOutcome::{Differs, Unread};
        assert_eq!(
            listed_says(Ok(((true, Stayed::Stayed), Some(true))), APP, "A1"),
            Ok("the simulator's launchd")
        );
        let cases = [
            (
                Ok(((false, Stayed::Lost(1)), Some(false))),
                Differs,
                "dev.smix.fixture had a process on A1 (the simulator's launchd) and it did not stay \
              so for 0.5 s on end (once in the 3 s it was looked for): it has none",
            ),
            (
                Ok(((false, Stayed::Never), Some(false))),
                Differs,
                "dev.smix.fixture has no process on A1 (the simulator's launchd), after looking until the 3 s bound",
            ),
            (
                Err("offline".into()),
                Unread,
                "the read back failed: offline",
            ),
        ];
        let mut checked = 1;
        for (read, outcome, why) in cases {
            let not = listed_says(read, APP, "A1").unwrap_err();
            assert_eq!(not.read_outcome(), outcome);
            assert_eq!(not.why(), why);
            checked += 1;
        }
        assert_eq!(checked, 4);
    }

    #[test]
    fn launch_mismatches_keep_the_observed_values_and_the_causes() {
        let named = || ReadValue::of(json!({"resumed": OTHER}));
        let none = || ReadValue::of(json!({"resumed": null}));
        let resumed = |now, stayed| twice(now, stayed).unwrap_err();
        let in_front = FailureCode::AppNotInForeground.usual_cause();
        let running = FailureCode::AppNotRunning.usual_cause();
        let cases = [
            (
                listed_says(Ok(((false, Stayed::Lost(1)), Some(false))), APP, "A1").unwrap_err(),
                ReadValue::flag(false),
                Some((running, Cause::App)),
            ),
            (
                listed_says(Ok(((false, Stayed::Never), Some(false))), APP, "A1").unwrap_err(),
                ReadValue::flag(false),
                Some((running, Cause::App)),
            ),
            (
                resumed(
                    Resumed::Named {
                        package: OTHER.into(),
                        activity: ".Main".into(),
                        user: None,
                        task: None,
                    },
                    Stayed::Lost(1),
                ),
                named(),
                Some((in_front, Cause::Device)),
            ),
            (
                resumed(
                    Resumed::Named {
                        package: OTHER.into(),
                        activity: ".Main".into(),
                        user: None,
                        task: None,
                    },
                    Stayed::Never,
                ),
                named(),
                Some((in_front, Cause::Device)),
            ),
            (resumed(Resumed::NoneResumed, Stayed::Lost(1)), none(), None),
            (
                resumed(Resumed::NoneResumed, Stayed::Never),
                none(),
                Some((in_front, Cause::Device)),
            ),
            (
                no_window("elsewhere".into()),
                ReadValue::flag(false),
                Some((in_front, Cause::Device)),
            ),
            (
                system_in_front("system in front".into()),
                ReadValue::flag(false),
                Some((Cause::Device, Cause::Device)),
            ),
        ];
        let (mut reads_checked, mut causes_checked) = (0, 0);
        for (not, read, cause) in cases {
            assert_eq!(not.read_outcome(), ReadOutcome::Differs);
            assert_eq!(not.read(), Some(&read), "{not:?}");
            reads_checked += 1;
            if let Some((usual_cause, literal_cause)) = cause {
                assert_eq!(not.whose(), Some(usual_cause), "{not:?}");
                assert_eq!(not.whose(), Some(literal_cause), "{not:?}");
                causes_checked += 1;
            }
        }
        assert_eq!(reads_checked, 8);
        assert_eq!(causes_checked, 7);
    }

    #[test]
    fn a_process_never_listed_reads_the_same_at_its_last_two_looks() {
        let never =
            |previous| listed_says(Ok(((false, Stayed::Never), previous)), APP, "A1").unwrap_err();
        assert_eq!(never(Some(false)).read(), Some(&ReadValue::flag(false)));
        let once = never(None);
        assert_eq!((once.whose(), once.last_reads()), (None, None), "{once:?}");
    }

    /// Read as asked and then two ways at the last two looks: what it was
    /// and both reads are said, and neither is the answer.
    #[test]
    fn a_launch_lost_at_the_last_look_is_still_changing_and_says_it_was_read() {
        let lost = listed_says(Ok(((false, Stayed::Lost(1)), Some(true))), APP, "A1").unwrap_err();
        assert_eq!(
            lost.last_reads(),
            Some(&[ReadValue::flag(true), ReadValue::flag(false)])
        );
        assert!(
            lost.why().ends_with(
                "read as asked at an earlier look, then running at one look and without a \
                 process at the next"
            ),
            "{lost:?}"
        );
        let resumed_at = |stayed| {
            let read = ((resumed(OTHER), stayed), Some(resumed(APP)));
            resumed_says(Ok(read), APP).unwrap_err()
        };
        let lost = resumed_at(Stayed::Lost(1));
        let value = |package: &str| ReadValue::of(json!({ "resumed": package }));
        assert_eq!(lost.last_reads(), Some(&[value(APP), value(OTHER)]));
        assert!(
            lost.why()
                .contains("read as asked at an earlier look, then dev.smix.fixture is resumed at"),
            "{lost:?}"
        );
        let never = ((resumed(OTHER), Stayed::Never), Some(Resumed::NoneResumed));
        let never = resumed_says(Ok(never), APP).unwrap_err();
        assert!(never.last_reads().is_some(), "{never:?}");
        assert!(
            never.why().contains(
                "adb dumpsys activity said no activity is resumed at one look and \
                 com.example.other is resumed at the next"
            ),
            "{never:?}"
        );
    }

    #[test]
    fn the_system_in_front_fails_the_launch() {
        let not = system_in_front("System UI holds the focus".into());
        crate::outcome::held::result_fails_on_what_it_read(
            crate::outcome::changes::SIM_LAUNCH.done(None, not.into()),
            "sim launch",
        );
    }
}
