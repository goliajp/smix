//! The screen family: read what is on the screen — the tree, a description, system popups.

use crate::CliError;
use crate::TreeArgs;
use crate::act;
use crate::describe_cmd;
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
    let p = runner_dial_port(port, device.as_deref())?;
    // Only for the caveat, which is about Android: shown only when the
    // device is known to be one, never for a platform not told.
    let ios = !runner_dial_target(port, device.as_deref(), platform)
        .is_ok_and(|(_, plat)| plat == smix_driver::Platform::Android);
    act::cmd_tree(json, p, keyboard, reader.to_act(), ios, device.as_deref())
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn describe(args: describe_cmd::DescribeArgs) -> Result<ExitCode, CliError> {
    let p = runner_dial_port(args.port, args.device.as_deref())?;
    describe_cmd::cmd_describe(args.json, args.compact, p)
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn system_popups(
    json: bool,
    port: Option<u16>,
    device: Option<String>,
) -> Result<ExitCode, CliError> {
    let p = runner_dial_port(port, device.as_deref())?;
    act::cmd_system_popups(json, p)
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn system_popup_action(
    popup_id: String,
    button_id: String,
    port: Option<u16>,
    device: Option<String>,
) -> Result<ExitCode, CliError> {
    let p = runner_dial_port(port, device.as_deref())?;
    act::cmd_system_popup_action(&popup_id, &button_id, p)
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}
