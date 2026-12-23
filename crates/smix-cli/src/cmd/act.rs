//! The act family: touch, type and gesture on the device through its runner.

use crate::ClearArgs;
use crate::CliError;
use crate::FillArgs;
use crate::FindArgs;
use crate::PressKeyArgs;
use crate::ScrollArgs;
use crate::TapArgs;
use crate::WaitForArgs;
use crate::act;
use crate::crown_cmd;
use crate::drag_cmd;
use crate::fill_secret;
use crate::hover_cmd;
use crate::pinch_cmd;
use crate::runner_target;
use crate::runner_target::runner_dial_target;
use crate::swipe_cmd;
use crate::window_cmd;
use std::process::ExitCode;
pub(crate) async fn tap(
    TapArgs {
        selector,
        ocr_locale,
        port,
        device,
        platform,
        then_screenshot,
        timeout_ms,
    }: TapArgs,
) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
    match then_screenshot {
        Some(out) => act::cmd_tap_then_screenshot(selector, p, plat, &out, timeout_ms)
            .await
            .map_err(CliError::from)?,
        None => act::cmd_tap(selector, p, plat, ocr_locale, timeout_ms)
            .await
            .map_err(CliError::from)?,
    }
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn find(
    FindArgs {
        selector,
        timeout_ms,
        ocr_locale,
        port,
        device,
        platform,
    }: FindArgs,
) -> Result<ExitCode, CliError> {
    // before the runner is dialled: a refused line asks nothing. clap
    // requires a selector whenever --timeout-ms is absent
    let (Some(selector), None) = (selector, timeout_ms) else {
        crate::outcome::failure::say(
            smix_error::Cause::Flow,
            "error: find looks once and takes no --timeout-ms; to wait for an element use \
             `smix wait-for <selector> --timeout-ms <ms>`",
        );
        return Ok(ExitCode::from(2));
    };
    let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
    act::cmd_find(selector, p, plat, ocr_locale)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn wait_for(
    WaitForArgs {
        selector,
        ocr_locale,
        timeout_ms,
        port,
        device,
        platform,
        absent,
    }: WaitForArgs,
) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
    act::cmd_wait_for(selector, timeout_ms, p, plat, absent, ocr_locale)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn fill(
    FillArgs {
        selector,
        text,
        text_env,
        reads,
        reads_env,
        set_text,
        force_key_events,
        port,
        device,
        platform,
    }: FillArgs,
) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
    let secret = text_env.is_some() || reads_env.is_some();
    let text = fill_secret::text_to_type(text.map(|t| t.0), text_env)
        .map_err(|why| CliError::said(smix_error::Cause::Flow, why))?;
    let reads = reads_env
        .map(|name| fill_secret::environment_text("--reads-env", name))
        .transpose()
        .map_err(|why| CliError::said(smix_error::Cause::Flow, why))?
        .or(reads.map(|r| r.0));
    let ask = smix_sdk::TypedAsk {
        reads,
        secret,
        key_events: force_key_events,
    };
    act::cmd_fill(selector, text, ask, p, plat, set_text)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn clear(
    ClearArgs {
        selector,
        force_key_events,
        port,
        device,
        platform,
    }: ClearArgs,
) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
    let ask = smix_sdk::TypedAsk {
        key_events: force_key_events,
        ..Default::default()
    };
    act::cmd_clear(selector, ask, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn press_key(
    PressKeyArgs {
        key,
        port,
        device,
        platform,
    }: PressKeyArgs,
) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
    act::cmd_press_key(key, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn scroll(
    ScrollArgs {
        selector,
        direction,
        port,
        device,
        platform,
    }: ScrollArgs,
) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
    act::cmd_scroll(selector, direction, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn pinch(args: pinch_cmd::PinchArgs) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
    pinch_cmd::cmd_pinch(args, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn rotate_crown(args: crown_cmd::CrownArgs) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
    crown_cmd::cmd_rotate_crown(args, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn long_press(args: drag_cmd::LongPressArgs) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
    drag_cmd::cmd_long_press(args, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn drag(args: drag_cmd::DragArgs) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
    drag_cmd::cmd_drag(args, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn hover(args: hover_cmd::HoverArgs) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
    hover_cmd::cmd_hover(args, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn window_size(args: window_cmd::WindowSizeArgs) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
    window_cmd::cmd_window_size(args, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn swipe(args: swipe_cmd::SwipeArgs) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
    swipe_cmd::cmd_swipe(args, p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn hide_keyboard(t: runner_target::RunnerTarget) -> Result<ExitCode, CliError> {
    let (p, plat) = runner_dial_target(t.port, t.device.as_deref(), t.platform)?;
    act::cmd_hide_keyboard(p, plat)
        .await
        .map_err(CliError::from)?;
    Ok(ExitCode::SUCCESS)
}
