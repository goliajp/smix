//! `smix sim launch`: start an app on any kind of device.

use serde_json::json;
use smix_adb::{AdbClient, AdbError, Resumed};
use smix_capsule::android_app_window::NotListed;
use smix_driver::looked::Unverified;
use smix_error::{Cause, FailureCode};
use smix_runner_wire::ReadValue;
use smix_simctl::registry::DeviceKind;
use smix_simctl::{LaunchResult, SimctlClient};

use crate::not_for_this_kind::Typed;
use crate::outcome::looked;
use crate::{CliError, device_control_for, device_kind_of, resolve_device};

/// A launch that was carried out.
pub(crate) struct Launched {
    /// The device it ran on.
    pub(crate) id: String,
    /// What read the app as running afterwards, or why nothing did.
    pub(crate) read: Result<&'static str, Unverified>,
    /// How long the read looked, when it was read again until it stayed.
    pub(crate) looked: Option<std::time::Duration>,
}

/// Start the app and say so, for a command that reports something else:
/// the launch is not read back, since nothing here would carry what the
/// read found, and on Android that read can wait on the app's window.
pub(crate) async fn run(
    simctl: &SimctlClient,
    device: &str,
    bundle_id: &str,
    child_env: &[(String, String)],
    launch_args: &[String],
) -> Result<(), CliError> {
    let started = start(simctl, device, bundle_id, child_env, launch_args).await?;
    started.say(bundle_id);
    Ok(())
}

/// Start the app, read it as running, and say it was launched.
pub(crate) async fn launch(
    simctl: &SimctlClient,
    device: &str,
    bundle_id: &str,
    child_env: &[(String, String)],
    launch_args: &[String],
) -> Result<Launched, CliError> {
    let started = start(simctl, device, bundle_id, child_env, launch_args).await?;
    let (read, looked) = read_back(device, started.kind, &started.udid, bundle_id).await;
    started.say(bundle_id);
    Ok(Launched {
        id: started.udid,
        read,
        looked,
    })
}

/// An app that was started, before anything is said of it.
struct Started {
    kind: DeviceKind,
    udid: String,
    pid: u32,
}

impl Started {
    fn say(&self, bundle_id: &str) {
        let Self { udid, pid, .. } = self;
        // `am start` reports no pid and the Android backend
        // returns 0 for it. Printing "(pid 0)" reads as a
        // process number rather than as its absence.
        if *pid == 0 {
            println!("launched: {bundle_id} on {udid}");
        } else {
            println!("launched: {bundle_id} on {udid} (pid {pid})");
        }
    }
}

async fn start(
    simctl: &SimctlClient,
    device: &str,
    bundle_id: &str,
    child_env: &[(String, String)],
    launch_args: &[String],
) -> Result<Started, CliError> {
    let kind = device_kind_of(device);
    let pairs: Vec<(&str, &str)> = child_env
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    // `SIMCTL_CHILD_*` is a CoreSimulator facility: the
    // simulator's launchd hands the variables to the
    // child. `am start` has no equivalent -- an activity
    // inherits the system's environment and nothing
    // else -- so passing them would be dropping them
    // silently, which §9 #1 ③ is about. Asked before the device is
    // looked for: its kind is in its record whether or not it is running.
    if !pairs.is_empty() && kind != DeviceKind::Simulator {
        let by = if kind == DeviceKind::PhysicalIos {
            "devicectl"
        } else {
            "adb"
        };
        return Err(CliError::not_for_this_kind(
            Typed::LaunchChildEnv,
            format!(
                "--child-env sets the launched process's environment, and only \
                 a simulator's launchd can do that; {device} is driven by \
                 {by}.\nInstead: pass the values as launch arguments, which \
                 every backend carries."
            ),
        ));
    }
    let udid = resolve_device(device)?;
    let pid = if kind == DeviceKind::Simulator {
        let LaunchResult { pid } = simctl
            .launch_with_args_and_env(&udid, bundle_id, launch_args, &pairs)
            .await?;
        pid
    } else {
        device_control_for(kind, &udid)
            .launch_with_args(&udid, bundle_id, launch_args, None)
            .await?
    };
    Ok(Started { kind, udid, pid })
}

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
async fn read_back(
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
            let read = looked::until_it_stays(look, |is| *is).await;
            let took = read.as_ref().ok().map(|read| read.took);
            let read = read.map(|read| read.read).map_err(|e| e.to_string());
            return (listed_says(read, app, id), took);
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
        let read = looked::until_it_stays(look, is_the_app).await;
        let took = read.as_ref().ok().map(|read| read.took);
        return (resumed_says(read.map(|read| read.read), app), took);
    };
    (window_list_says(id, app, port).await, None)
}

/// The runner's window list, waited on until it has the app.
async fn window_list_says(id: &str, app: &str, port: u16) -> Result<&'static str, Unverified> {
    let (serial, name) = (id.to_string(), app.to_string());
    tokio::task::spawn_blocking(move || {
        smix_capsule::android_app_window::await_listed(&serial, port, &name)
    })
    .await
    .map_err(|e| Unverified::unread(format!("the wait for the app's window ended early: {e}")))?
    .map_err(not_listed)
    .map(|()| "the runner's window list")
}

fn not_listed(not: NotListed) -> Unverified {
    match not {
        NotListed::Unread(why) => Unverified::unread(why),
        NotListed::Elsewhere(why) | NotListed::NotWithin(why) => Unverified::differs(
            FailureCode::AppNotInForeground.usual_cause(),
            ReadValue::flag(false),
            why,
        ),
        NotListed::SystemInFront(why) => {
            Unverified::differs(Cause::Device, ReadValue::flag(false), why)
        }
    }
}

/// What the looks at the simulator's launchd say about a launch.
fn listed_says(
    read: Result<(bool, looked::Stayed), String>,
    app: &str,
    id: &str,
) -> Result<&'static str, Unverified> {
    const LIST: &str = "the simulator's launchd";
    match read {
        Ok((_, looked::Stayed::Stayed)) => Ok(LIST),
        Ok((_, looked::Stayed::Lost(lost))) => Err(Unverified::differs(
            FailureCode::AppNotRunning.usual_cause(),
            ReadValue::flag(false),
            looked::and_did_not_stay(
                format_args!("{app} had a process on {id} ({LIST})"),
                lost,
                "it has none",
            ),
        )),
        Ok((_, looked::Stayed::Never)) => Err(Unverified::differs(
            FailureCode::AppNotRunning.usual_cause(),
            ReadValue::flag(false),
            looked::for_the_bound(format_args!("{app} has no process on {id} ({LIST}),")),
        )),
        Err(e) => Err(Unverified::unread(format!("the read back failed: {e}"))),
    }
}

/// What the looks at the activity manager's resumed activity say about a
/// launch on a device with no runner to ask.
fn resumed_says(
    resumed: Result<(Resumed, looked::Stayed), AdbError>,
    app: &str,
) -> Result<&'static str, Unverified> {
    use looked::Stayed;
    const UNREAD: &str = "(no runner is up for the device, so its window list was not read)";
    let (now, stayed) =
        resumed.map_err(|e| Unverified::unread(format!("the read back failed: {e}")))?;
    let lost_words = |lost, now: &str| {
        looked::and_did_not_stay(
            format_args!("adb dumpsys activity said {app} was resumed"),
            lost,
            format_args!("{now} {UNREAD}"),
        )
    };
    let never_none = || {
        looked::for_the_bound(format_args!(
            "{app} was started and adb dumpsys activity names no resumed activity {UNREAD},"
        ))
    };
    match (stayed, now) {
        (Stayed::Stayed, _) => Ok("adb dumpsys activity"),
        (Stayed::Lost(lost), Resumed::Named { package, .. }) => Err(Unverified::differs(
            FailureCode::AppNotInForeground.usual_cause(),
            ReadValue::of(json!({"resumed": package})),
            lost_words(lost, &format!("{package} is resumed")),
        )),
        (Stayed::Lost(lost), Resumed::NoneResumed) => Err(Unverified::differs(
            FailureCode::AppNotInForeground.usual_cause(),
            ReadValue::of(json!({"resumed": null})),
            lost_words(lost, "it names no resumed activity"),
        )),
        (Stayed::Lost(lost), Resumed::NoLine | Resumed::Unparsed) => Err(Unverified::unread(
            lost_words(lost, "it names no resumed activity"),
        )),
        (Stayed::Never, Resumed::Named { package, .. }) => Err(Unverified::differs(
            FailureCode::AppNotInForeground.usual_cause(),
            ReadValue::of(json!({"resumed": package})),
            looked::for_the_bound(format_args!(
                "adb dumpsys activity says {package} is resumed, not {app} {UNREAD},"
            )),
        )),
        (Stayed::Never, Resumed::NoneResumed) => Err(Unverified::differs(
            FailureCode::AppNotInForeground.usual_cause(),
            ReadValue::of(json!({"resumed": null})),
            never_none(),
        )),
        (Stayed::Never, Resumed::NoLine | Resumed::Unparsed) => {
            Err(Unverified::unread(never_none()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use looked::Stayed;
    use smix_runner_wire::ReadOutcome;

    const APP: &str = "dev.smix.fixture";
    const OTHER: &str = "com.example.other";
    const NO_RUNNER: &str = "(no runner is up for the device, so its window list was not read)";

    fn resumed(package: &str) -> Resumed {
        Resumed::Named {
            package: package.into(),
            activity: ".Main".into(),
        }
    }

    #[test]
    fn without_a_runner_the_resumed_activity_is_what_is_read() {
        use ReadOutcome::{Differs, Unread};
        assert_eq!(
            resumed_says(Ok((resumed(APP), Stayed::Stayed)), APP),
            Ok("adb dumpsys activity")
        );
        let none = format!(
            "{APP} was started and adb dumpsys activity names no resumed activity {NO_RUNNER}, after looking until the 3 s bound"
        );
        let cases = [
            (Resumed::NoneResumed, Differs, none.clone()),
            (Resumed::NoLine, Unread, none.clone()),
            (Resumed::Unparsed, Unread, none),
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
            let not = resumed_says(Ok((now, Stayed::Never)), APP).unwrap_err();
            assert_eq!(not.read_outcome(), outcome, "{not:?}");
            assert_eq!(not.why(), why);
            checked += 1;
        }
        let not = resumed_says(Err(AdbError::CannotStart("offline".into())), APP).unwrap_err();
        assert_eq!(not.read_outcome(), Unread);
        assert_eq!(not.why(), "the read back failed: offline");
        assert_eq!(checked + 1, 6);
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
                    "{prefix} (2 times in the 3 s it was looked for): it names no resumed activity {NO_RUNNER}"
                ),
            ),
            (
                Resumed::Unparsed,
                2,
                Unread,
                format!(
                    "{prefix} (2 times in the 3 s it was looked for): it names no resumed activity {NO_RUNNER}"
                ),
            ),
        ];
        let mut checked = 0;
        for (now, times, outcome, why) in cases {
            let not = resumed_says(Ok((now, Stayed::Lost(times))), APP).unwrap_err();
            assert_eq!(not.read_outcome(), outcome, "{not:?}");
            assert_eq!(not.why(), why);
            checked += 1;
        }
        assert_eq!(checked, 4);
    }

    #[test]
    fn launchd_says_whether_it_read_an_app_process() {
        use ReadOutcome::{Differs, Unread};
        assert_eq!(
            listed_says(Ok((true, Stayed::Stayed)), APP, "A1"),
            Ok("the simulator's launchd")
        );
        let cases = [
            (
                Ok((false, Stayed::Lost(1))),
                Differs,
                "dev.smix.fixture had a process on A1 (the simulator's launchd) and it did not stay \
              so for 0.5 s on end (once in the 3 s it was looked for): it has none",
            ),
            (
                Ok((false, Stayed::Never)),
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
        let resumed = |now, stayed| resumed_says(Ok((now, stayed)), APP).unwrap_err();
        let in_front = FailureCode::AppNotInForeground.usual_cause();
        let running = FailureCode::AppNotRunning.usual_cause();
        let cases = [
            (
                listed_says(Ok((false, Stayed::Lost(1))), APP, "A1").unwrap_err(),
                ReadValue::flag(false),
                Some((running, Cause::App)),
            ),
            (
                listed_says(Ok((false, Stayed::Never)), APP, "A1").unwrap_err(),
                ReadValue::flag(false),
                Some((running, Cause::App)),
            ),
            (
                resumed(
                    Resumed::Named {
                        package: OTHER.into(),
                        activity: ".Main".into(),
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
                not_listed(NotListed::Elsewhere("elsewhere".into())),
                ReadValue::flag(false),
                Some((in_front, Cause::Device)),
            ),
            (
                not_listed(NotListed::NotWithin("not within".into())),
                ReadValue::flag(false),
                Some((in_front, Cause::Device)),
            ),
            (
                not_listed(NotListed::SystemInFront("system in front".into())),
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
        assert_eq!(reads_checked, 9);
        assert_eq!(causes_checked, 8);
        let not = not_listed(NotListed::Unread("read failed".into()));
        assert_eq!(not.read_outcome(), ReadOutcome::Unread);
        assert_eq!(not.why(), "read failed");
    }
}
