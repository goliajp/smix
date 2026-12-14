//! `smix sim launch`: start an app on any kind of device.

use smix_driver::looked::Unverified;
use smix_simctl::registry::DeviceKind;
use smix_simctl::{LaunchResult, SimctlClient};

use crate::not_for_this_kind::Typed;
use crate::{CliError, device_control_for, device_kind_of, resolve_device};

mod read_back;
pub(crate) use read_back::RUNNER_WINDOW_LIST;
use read_back::read_back;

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
