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
        .map_err(|e| CliError::Other(e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

/// The port a screen read dials. A platform said outright stands in for a
/// device this machine has not registered.
fn dial(target: &RunnerTarget) -> Result<u16, CliError> {
    match target.platform {
        Some(_) => runner_dial_target(target.port, target.device.as_deref(), target.platform)
            .map(|(port, _)| port),
        None => runner_dial_port(target.port, target.device.as_deref()),
    }
}

pub(crate) async fn describe(args: describe_cmd::DescribeArgs) -> Result<ExitCode, CliError> {
    let p = dial(&args.target)?;
    describe_cmd::cmd_describe(args.json, args.compact, p)
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn system_popups(json: bool, target: RunnerTarget) -> Result<ExitCode, CliError> {
    let p = dial(&target)?;
    act::cmd_system_popups(json, p)
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn system_popup_action(
    popup_id: String,
    button_id: String,
    target: RunnerTarget,
) -> Result<ExitCode, CliError> {
    let p = dial(&target)?;
    act::cmd_system_popup_action(&popup_id, &button_id, p)
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}
