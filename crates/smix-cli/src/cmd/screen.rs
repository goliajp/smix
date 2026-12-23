//! The screen family: read what is on the screen — the tree, a description, system popups.

use crate::CliError;
use crate::TreeArgs;
use crate::act;
use crate::describe_cmd;
use crate::runner_target::RunnerTarget;
use crate::runner_target::runner_dial_port;
use crate::runner_target::runner_dial_target;
use std::process::ExitCode;
pub(crate) async fn tree(
    TreeArgs {
        json,
        port,
        device,
        platform,
        keyboard,
        reader,
    }: TreeArgs,
) -> Result<ExitCode, CliError> {
    let (p, ios) = if device.is_some() || platform.is_some() {
        let (port, platform) = runner_dial_target(port, device.as_deref(), platform)?;
        (port, platform == smix_driver::Platform::Ios)
    } else {
        // An unnamed port may reach an unregistered relay. It can still serve a tree.
        let port = runner_dial_port(port, None)?;
        let android = runner_dial_target(Some(port), None, None)
            .is_ok_and(|(_, platform)| platform == smix_driver::Platform::Android);
        (port, !android)
    };
    act::cmd_tree(json, p, keyboard, reader.to_act(), ios, device.as_deref())
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

/// The port a screen read dials. A platform said outright stands in for a
/// device this machine has not registered.
fn dial(target: &RunnerTarget) -> Result<u16, CliError> {
    dial_as(target).map(|(port, _)| port)
}

/// [`dial`], with the platform the command line said outright; `None` where
/// it said none, as the default a bare port gets says nothing of the device.
fn dial_as(target: &RunnerTarget) -> Result<(u16, Option<smix_driver::Platform>), CliError> {
    let device = target.device.as_deref();
    Ok(match target.platform {
        Some(_) => {
            let (port, said) = runner_dial_target(target.port, device, target.platform)?;
            (port, Some(said))
        }
        None => (runner_dial_port(target.port, device)?, None),
    })
}

pub(crate) async fn describe(args: describe_cmd::DescribeArgs) -> Result<ExitCode, CliError> {
    let p = dial(&args.target)?;
    describe_cmd::cmd_describe(args.json, args.compact, p)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn system_popups(json: bool, target: RunnerTarget) -> Result<ExitCode, CliError> {
    let p = dial(&target)?;
    act::cmd_system_popups(json, p)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn system_popup_action(
    popup: crate::args::PopupActionArgs,
    target: RunnerTarget,
) -> Result<ExitCode, CliError> {
    let (p, said) = dial_as(&target)?;
    let (id, button) = (&popup.popup_id, &popup.button_id);
    act::cmd_system_popup_action(id, button, popup.wait.timeout_ms, p, said)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}
