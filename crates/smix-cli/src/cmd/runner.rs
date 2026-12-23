//! The runner family: bring the on-device runner up and down, forward it, install it.

use super::host_read_back as read_back;
use crate::CliError;
use crate::RunnerAction;
use crate::act;
use crate::not_for_this_kind::Typed;
use crate::platform::RunPlatform;
use crate::platform::said_or_registered;
use crate::resolve_android_serial;
use crate::resolve_device;
use crate::runner_down;
use smix_error::Cause;
use smix_runner_sources::RunnerPlatform;
use std::path::PathBuf;
use std::process::ExitCode;

mod built_as;
pub(crate) mod by_kind;
mod forwarded;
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
            let udid = by_kind::resolved("runner_forward", &device)?;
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
            let connector = smix_usbmux::forward::UsbmuxConnector {
                device_id: found.device_id,
                device_port: port,
            };
            let connector = std::sync::Arc::new(connector);
            match forwarded::until_unregistered(connector, &udid, port, |local| {
                println!("forwarding 127.0.0.1:{local} -> {udid}:{port}");
            })? {}
        }
        RunnerAction::Uninstall { platform, device } => {
            by_kind::platform_agrees(platform, Some(&device))?;
            let platform = said_or_registered(platform, Some(&device), RunPlatform::Android)
                .map_err(whose::no_platform)?;
            by_kind::supported(
                "runner_uninstall",
                by_kind::kind_on(platform, &device),
                &device,
            )?;
            match platform {
                RunPlatform::Android => {
                    let serial = resolve_android_serial(&device)?;
                    smix_capsule::runner_android::uninstall(&serial)
                        .map_err(whose::not_uninstalled)?;
                    read_back::runner_uninstalled(
                        &serial,
                        smix_capsule::runner_android::runner_installed(&serial),
                    );
                }
                RunPlatform::Ios => {
                    let udid = resolve_device(&device)?;
                    smix_capsule::runner::uninstall_simulator(&udid)
                        .await
                        .map_err(whose_ios::not_uninstalled)?;
                    let there = smix_capsule::runner::simulator_runner_installed(&udid).await;
                    read_back::runner_uninstalled(&udid, there.map_err(|e| e.to_string()));
                }
            }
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
            by_kind::platform_agrees(platform, device.as_deref())?;
            let platform = match &device {
                Some(d) => {
                    let platform = said_or_registered(platform, Some(d), RunPlatform::Ios)
                        .map_err(whose::no_platform)?;
                    by_kind::supported("runner_cycle", by_kind::kind_on(platform, d), d)?;
                    platform
                }
                None if platform == Some(RunPlatform::Android) => {
                    return Err(CliError::not_for_this_kind(
                        Typed::RunnerAndroidNeedsDevice,
                        "an Android runner is reached through its device: add --device <serial>",
                    ));
                }
                None => RunPlatform::Ios,
            };
            if platform == RunPlatform::Android {
                by_kind::no_runner_project("runner cycle", runner_project.as_deref())?;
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
                Some(serial) if platform == RunPlatform::Android => {
                    cycle_android(&root, serial, port)?;
                    cycle.done().await;
                    return Ok(ExitCode::SUCCESS);
                }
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
        RunnerAction::Install {
            platform,
            path,
            force,
        } => match (platform, path) {
            (RunPlatform::Android, Some(_)) => {
                return Err(CliError::not_for_this_kind(
                    Typed::RunnerInstallAndroidPath,
                    "--path takes the iOS runner's sources; the Android ones are installed under \
                     the machine directory: leave --path out",
                ));
            }
            (RunPlatform::Ios, Some(target)) => install::runner_install_into(&target, force)?,
            (RunPlatform::Ios, None) => {
                install::runner_install_default(RunnerPlatform::Ios, force)?;
            }
            (RunPlatform::Android, None) => {
                install::runner_install_default(RunnerPlatform::Android, force)?;
            }
        },
    }
    Ok(ExitCode::SUCCESS)
}

/// Stop the runner of the Android device `serial` and bring it up again on
/// `port`, with the app it was brought up for in front.
fn cycle_android(root: &std::path::Path, serial: &str, port: u16) -> Result<(), CliError> {
    let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
    let opts = smix_capsule::runner_android::UpOptions {
        timeout_secs: up::android_timeout_secs()?,
        app: crate::runner_target::recorded_bundle(&leases, serial).map_err(CliError::host)?,
        ..Default::default()
    };
    smix_capsule::runner_android::cycle(root, serial, port, None, &opts)
        .map_err(whose_ios::not_cycled)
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
    by_kind::supported("runner_supervise", by_kind::kind_on(platform, d), d)?;
    if platform == RunPlatform::Android {
        by_kind::no_runner_project("runner supervise", runner_project)?;
    }
    let recorded = runner_down::ios_supervise_port(d, runner_down::recorded_port(d)?, port.typed())
        .map_err(|named| CliError::said(Cause::Flow, named))?;
    let udid = resolve_device(d)?;
    smix_capsule::runner::supervise_device(root, &udid, Some(recorded), runner_project)
        .map_err(whose_ios::not_supervised)
}
