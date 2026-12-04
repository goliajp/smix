//! The authoring family: write flows from what the runner sees and records.

use crate::AuthoringAction;
use crate::CliError;
use crate::authoring;
use crate::lookup_registered;
use crate::runner_target::runner_dial_port;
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
            app_id,
            test_fn_name,
        } => authoring::cmd_generate(input, format, output, app_id, test_fn_name).await,
        AuthoringAction::TapRecord {
            output,
            duration,
            format,
            port,
            device,
            app_id,
            test_fn_name,
        } => {
            // The run_port ladder, with the Android runner's 28080 as
            // the final rung: tap-record is Android-only today.
            let port = port
                .or_else(|| {
                    device
                        .as_deref()
                        .and_then(lookup_registered)
                        .and_then(|sim| sim.runner_port)
                })
                .unwrap_or(smix_runner_wire::DEFAULT_ANDROID_RUNNER_PORT);
            authoring::cmd_tap_record(port, duration, format, output, app_id, test_fn_name).await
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
            bundle,
            output,
        } => authoring::cmd_propose(flow, bundle, output).await,
        AuthoringAction::Record {
            output,
            duration_secs,
            interval_ms,
            port,
            device,
            app_id,
        } => {
            authoring::cmd_record_session(
                runner_dial_port(port, device.as_deref())?,
                duration_secs,
                interval_ms,
                output,
                app_id,
            )
            .await
        }
    }
}
