//! The capsule family: bring a recording session up and down on a device.

use crate::CapsuleAction;
use crate::CliError;
use crate::act;
use crate::capsule;
use crate::cmd::smix_workspace_root;
use crate::device_kind_of;
use crate::resolve_device;
use std::process::ExitCode;
pub(crate) async fn capsule(action: CapsuleAction) -> Result<ExitCode, CliError> {
    let root = smix_workspace_root()?;
    let port = match &action {
        CapsuleAction::Up { runner_port: p, .. } | CapsuleAction::Down { runner_port: p, .. } => {
            act::runner_port(*p)?
        }
    };
    let capture_endpoint = std::env::var("SMIX_CAPTURE_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:8787".to_string());
    match action {
        CapsuleAction::Up {
            device,
            app: bundle,
            soft,
            require_hard,
            no_capture,
            no_launch,
            ..
        } => {
            let udid = resolve_device(&device)?;
            capsule::capsule_supports(device_kind_of(&device), &device).map_err(CliError::Other)?;
            capsule::up(capsule::UpOptions {
                root: &root,
                udid: &udid,
                runner_port: port,
                capture_endpoint: &capture_endpoint,
                bundle: Some(&bundle),
                soft,
                require_hard,
                no_capture,
                no_launch,
            })
            .await
            .map_err(CliError::Other)?;
        }
        CapsuleAction::Down { device, .. } => {
            let udid = resolve_device(&device)?;
            capsule::capsule_supports(device_kind_of(&device), &device).map_err(CliError::Other)?;
            capsule::down(&root, &udid).await.map_err(CliError::Other)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
