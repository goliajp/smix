//! The authoring family: write flows from what the runner sees and records.

use crate::AuthoringAction;
use crate::CliError;
use crate::authoring;
use crate::platform::RunPlatform;
use crate::runner_target::runner_dial_port;
use crate::runner_target::runner_dial_target;
use std::process::ExitCode;
pub(crate) async fn authoring(action: AuthoringAction) -> Result<ExitCode, CliError> {
    match action {
        AuthoringAction::Suggest {
            partial,
            port,
            device,
        } => authoring::cmd_suggest(runner_dial_port(port, device.as_deref())?, partial).await,
        AuthoringAction::Generate {
            input,
            format,
            output,
            app,
            test_fn_name,
        } => authoring::cmd_generate(input, format, output, app, test_fn_name).await,
        AuthoringAction::CaptureTaps {
            output,
            duration_ms,
            format,
            port,
            device,
            app,
            test_fn_name,
        } => {
            let (port, _) =
                runner_dial_target(port, device.as_deref(), Some(RunPlatform::Android))?;
            let duration = std::time::Duration::from_millis(duration_ms);
            authoring::cmd_capture_taps(port, duration, format, output, app, test_fn_name).await
        }
        AuthoringAction::CaptureTree {
            output,
            port,
            device,
        } => authoring::cmd_capture_tree(runner_dial_port(port, device.as_deref())?, output).await,
        AuthoringAction::DiffTree {
            baseline,
            port,
            device,
        } => authoring::cmd_diff_tree(runner_dial_port(port, device.as_deref())?, baseline).await,
        AuthoringAction::Propose {
            flow,
            bundle_dir,
            output,
        } => authoring::cmd_propose(flow, bundle_dir, output).await,
        AuthoringAction::SampleTree {
            output,
            duration_ms,
            interval_ms,
            port,
            device,
            app,
        } => {
            authoring::cmd_sample_tree(
                runner_dial_port(port, device.as_deref())?,
                std::time::Duration::from_millis(duration_ms),
                interval_ms,
                output,
                app,
            )
            .await
        }
    }
}
