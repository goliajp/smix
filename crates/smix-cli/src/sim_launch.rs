//! `smix sim launch`: start an app on any kind of device.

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
    pub(crate) read: Result<&'static str, String>,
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
    let read = read_back(device, started.kind, &started.udid, bundle_id).await;
    started.say(bundle_id);
    Ok(Launched {
        id: started.udid,
        read,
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
            .await
            .map_err(|e| CliError::Other(e.to_string()))?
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
async fn read_back(
    device: &str,
    kind: DeviceKind,
    id: &str,
    app: &str,
) -> Result<&'static str, String> {
    match kind {
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {}
        DeviceKind::Simulator => {
            let simctl = &SimctlClient::new();
            let look = || async move { simctl.app_is_running(id, app).await };
            let read = looked::until_it_stays(look, |is| *is).await;
            return listed_says(read.map_err(|e| e.to_string()), app, id);
        }
        DeviceKind::PhysicalIos => return Err(crate::sim_read_back::NO_PHONE_READ.to_string()),
    }
    let port = crate::runner_target::recorded_runner_port(device)
        .map_err(|e| format!("whether a runner is up for the device could not be read: {e}"))?;
    let Some(port) = port else {
        // the activity manager names the app as resumed a moment after the start
        let adb = &smix_adb::AdbClient::new();
        let look = || async move { adb.resumed_activity(id).await };
        let is_the_app = |resumed: &Option<(String, String)>| {
            resumed.as_ref().is_some_and(|(package, _)| package == app)
        };
        return resumed_says(looked::until_it_stays(look, is_the_app).await, app);
    };
    let (serial, name) = (id.to_string(), app.to_string());
    tokio::task::spawn_blocking(move || {
        smix_capsule::android_app_window::await_listed(&serial, port, &name)
    })
    .await
    .map_err(|e| format!("the wait for the app's window ended early: {e}"))?
    .map(|()| "the runner's window list")
}

/// What the looks at the simulator's launchd say about a launch.
fn listed_says(
    read: Result<(bool, looked::Stayed), String>,
    app: &str,
    id: &str,
) -> Result<&'static str, String> {
    const LIST: &str = "the simulator's launchd";
    match read {
        Ok((_, looked::Stayed::Stayed)) => Ok(LIST),
        Ok((_, looked::Stayed::Lost(lost))) => Err(looked::and_did_not_stay(
            format_args!("{app} had a process on {id} ({LIST})"),
            lost,
            "it has none",
        )),
        Ok((_, looked::Stayed::Never)) => Err(looked::for_the_bound(format_args!(
            "{app} has no process on {id} ({LIST}),"
        ))),
        Err(e) => Err(format!("the read back failed: {e}")),
    }
}

/// What the looks at the activity manager's resumed activity say about a
/// launch on a device with no runner to ask.
fn resumed_says(
    resumed: Result<(Option<(String, String)>, looked::Stayed), smix_adb::AdbError>,
    app: &str,
) -> Result<&'static str, String> {
    const UNREAD: &str = "(no runner is up for the device, so its window list was not read)";
    let (now, stayed) = match resumed {
        Ok((now, stayed)) => (now.map(|(package, _)| package), stayed),
        Err(e) => return Err(format!("the read back failed: {e}")),
    };
    match (stayed, now) {
        (looked::Stayed::Stayed, _) => Ok("adb dumpsys activity"),
        (looked::Stayed::Lost(lost), now) => Err(looked::and_did_not_stay(
            format_args!("adb dumpsys activity said {app} was resumed"),
            lost,
            match now {
                Some(package) => format!("{package} is resumed {UNREAD}"),
                None => format!("it names no resumed activity {UNREAD}"),
            },
        )),
        (looked::Stayed::Never, Some(package)) => Err(looked::for_the_bound(format_args!(
            "adb dumpsys activity says {package} is resumed, not {app} {UNREAD},"
        ))),
        (looked::Stayed::Never, None) => Err(looked::for_the_bound(format_args!(
            "{app} was started and adb dumpsys activity names no resumed activity {UNREAD},"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use looked::Stayed;

    fn resumed(package: &str) -> Option<(String, String)> {
        Some((package.to_string(), ".Main".to_string()))
    }

    const APP: &str = "dev.smix.fixture";

    #[test]
    fn without_a_runner_the_resumed_activity_is_what_is_read() {
        assert_eq!(
            resumed_says(Ok((resumed(APP), Stayed::Stayed)), APP),
            Ok("adb dumpsys activity")
        );
        let never = |now| resumed_says(Ok((now, Stayed::Never)), APP).unwrap_err();
        let other = never(resumed("com.example.other"));
        assert_eq!(
            other,
            "adb dumpsys activity says com.example.other is resumed, not dev.smix.fixture (no \
             runner is up for the device, so its window list was not read), after looking for 3 s"
        );
        let none = never(None);
        assert!(none.contains("no resumed activity"), "{none}");
    }

    #[test]
    fn an_app_that_was_read_and_lost_is_said_with_what_is_read_now() {
        let lost = |now, times| resumed_says(Ok((now, Stayed::Lost(times))), APP).unwrap_err();
        assert_eq!(
            lost(resumed("com.example.other"), 1),
            "adb dumpsys activity said dev.smix.fixture was resumed and it did not stay so for \
             0.5 s on end (once in the 3 s it was looked for): com.example.other is resumed (no \
             runner is up for the device, so its window list was not read)"
        );
        let none = lost(None, 2);
        assert!(
            none.contains("(2 times in the 3 s it was looked for): it names no resumed activity"),
            "{none}"
        );
        assert_eq!(
            listed_says(Ok((true, Stayed::Stayed)), APP, "A1"),
            Ok("the simulator's launchd")
        );
        assert_eq!(
            listed_says(Ok((false, Stayed::Lost(1))), APP, "A1").unwrap_err(),
            "dev.smix.fixture had a process on A1 (the simulator's launchd) and it did not stay \
             so for 0.5 s on end (once in the 3 s it was looked for): it has none"
        );
        assert_eq!(
            listed_says(Ok((false, Stayed::Never)), APP, "A1").unwrap_err(),
            "dev.smix.fixture has no process on A1 (the simulator's launchd), after looking for \
             3 s"
        );
        assert_eq!(
            listed_says(Err("offline".into()), APP, "A1").unwrap_err(),
            "the read back failed: offline"
        );
    }
}
