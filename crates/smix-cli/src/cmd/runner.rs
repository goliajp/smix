//! The runner family: bring the on-device runner up and down, forward it, install it.

use super::host_read_back as read_back;
use crate::CliError;
use crate::RunnerAction;
use crate::act;
use crate::platform::RunPlatform;
use crate::platform::said_or_registered;
use crate::resolve_android_serial;
use crate::resolve_device;
use crate::runner_down;
use smix_error::Cause;
use std::path::PathBuf;
use std::process::ExitCode;

mod built_as;
mod install;
mod signed_as;
mod up;
mod up_ios;
pub(crate) mod whose;
mod whose_android;
pub(crate) mod whose_ios;

pub(crate) async fn runner(root: PathBuf, action: RunnerAction) -> Result<ExitCode, CliError> {
    match action {
        RunnerAction::Up {
            device,
            platform,
            app,
            runner_project,
            runner_port: port_flag,
            supervise,
            team,
            runner_bundle_prefix,
            no_launch,
            force,
            take_over,
        } => {
            return up::up(
                root,
                device,
                platform,
                app,
                runner_project,
                port_flag,
                supervise,
                team,
                runner_bundle_prefix,
                no_launch,
                force,
                take_over,
            )
            .await;
        }
        RunnerAction::Forward {
            device,
            device_port: port,
        } => {
            let udid = resolve_device(&device)?;
            let Some(found) = smix_usbmux::find_by_serial(&udid).map_err(whose::usbmux)? else {
                // addressed a moment ago, and not on the bus
                return Err(CliError::said(
                    Cause::Device,
                    format!(
                        "usbmux does not see device {udid}. It is the transport smix \
                     drives through, so its view is the one that counts — a device \
                     `devicectl` calls available can still be off the USB bus.\n\
                     Check the cable, then `smix sim list`."
                    ),
                ));
            };
            let forward = smix_usbmux::forward(found.device_id, port, port)
                .map_err(|e| CliError::host(format!("bind 127.0.0.1:{port}: {e}")))?;
            println!(
                "forwarding 127.0.0.1:{} -> {udid}:{port}",
                forward.local_port()
            );
            // Hold it open. The forwarder lives for as long as
            // this process does, which is the whole reason this
            // subcommand exists — a listener in the `runner up`
            // process would die with it.
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        }
        RunnerAction::Uninstall { platform, device } => {
            let platform = said_or_registered(platform, Some(&device), RunPlatform::Android)
                .map_err(whose::no_platform)?;
            if platform != RunPlatform::Android {
                return Err(CliError::said(
                    Cause::Flow,
                    "runner uninstall is Android-only: the iOS runner is launched by \
                     xcodebuild and installs no standalone package",
                ));
            }
            let serial = resolve_android_serial(&device)?;
            smix_capsule::runner_android::uninstall(&serial).map_err(whose::not_uninstalled)?;
            read_back::runner_uninstalled(&serial);
        }
        RunnerAction::Down {
            platform,
            device,
            include_unrecorded,
            take_over,
            runner_port,
            runner_port_from_env,
        } => {
            runner_down::run(
                platform,
                device,
                include_unrecorded,
                take_over,
                runner_down::PortSaid::new(runner_port, runner_port_from_env),
            )
            .await?
        }
        RunnerAction::Cycle {
            platform,
            device,
            runner_project,
            runner_port: port_flag,
            runner_port_from_env,
        } => {
            // a capability that is not there is refused by name
            let platform = said_or_registered(platform, device.as_deref(), RunPlatform::Ios)
                .map_err(whose::no_platform)?;
            if platform == RunPlatform::Android {
                return Err(CliError::said(
                    Cause::Flow,
                    "runner cycle has no Android path. Cycling restarts the \
                     xcodebuild test host, and the Android runner is an \
                     instrumentation with no counterpart to restart. Use \
                     `smix runner down --platform android --device <serial>` \
                     then `smix runner up --platform android --device \
                     <serial>`.",
                ));
            }
            let (id, port) = match &device {
                Some(d) => {
                    let typed = runner_down::PortSaid::new(port_flag, runner_port_from_env).typed();
                    let port =
                        runner_down::ios_cycle_port(d, runner_down::recorded_port(d)?, typed)
                            .map_err(|named| CliError::said(Cause::Flow, named))?;
                    (Some(resolve_device(d)?), port)
                }
                None => (None, act::runner_port(port_flag)?),
            };
            let cycle = read_back::Cycle::before(id.as_deref(), port).await;
            match &id {
                Some(udid) => {
                    smix_capsule::runner::cycle_device(&root, udid, runner_project.as_deref())
                }
                None => smix_capsule::runner::cycle(&root, port, runner_project.as_deref()),
            }
            .map_err(whose_ios::not_cycled)?;
            cycle.done().await;
        }
        RunnerAction::Supervise {
            device,
            runner_project,
            runner_port,
            runner_port_from_env,
        } => {
            let port = runner_down::PortSaid::new(runner_port, runner_port_from_env);
            supervise(&root, device.as_deref(), port, runner_project.as_deref())?;
        }
        RunnerAction::Install { path, force } => {
            if let Some(target) = path {
                install::runner_install_into(&target, force)?;
            } else {
                install::runner_install_default(force)?;
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Stay in the foreground beside one runner: the device's own when one is
/// named, else the one on the port.
fn supervise(
    root: &std::path::Path,
    device: Option<&str>,
    port: runner_down::PortSaid,
    runner_project: Option<&std::path::Path>,
) -> Result<(), CliError> {
    let Some(d) = device else {
        let port = act::runner_port(port.said())?;
        return smix_capsule::runner::supervise(root, port, runner_project)
            .map_err(whose_ios::not_supervised);
    };
    let platform =
        said_or_registered(None, Some(d), RunPlatform::Ios).map_err(whose::no_platform)?;
    if platform == RunPlatform::Android {
        return Err(CliError::said(
            Cause::Flow,
            "runner supervise has no Android path. It restarts the xcodebuild test host, and \
             the Android runner is an instrumentation with no counterpart to restart.",
        ));
    }
    let recorded = runner_down::ios_supervise_port(d, runner_down::recorded_port(d)?, port.typed())
        .map_err(|named| CliError::said(Cause::Flow, named))?;
    let udid = resolve_device(d)?;
    smix_capsule::runner::supervise_device(root, &udid, Some(recorded), runner_project)
        .map_err(whose_ios::not_supervised)
}
