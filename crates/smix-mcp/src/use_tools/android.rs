//! `smix_use` on an Android device: bringing its runner up.

use rmcp::ErrorData as McpError;
use smix_capsule::runner::{ANDROID_UP_TIMEOUT_SECS, up_timeout_secs};
use smix_capsule::runner_android::UpOptions;
use smix_mcp::Target;
use smix_mcp::device_hold::another_s_port;
use smix_sdk::port_owner::{Verdict, ask_android, decide};

/// Bring the runner up on `target` for `bundle`. A device somebody else
/// holds is left to them: nobody is watching who could say to take it over.
///
/// # Errors
///
/// What stopped the runner, or whose port it came up on.
pub(super) async fn bring_up(target: &Target, bundle: Option<String>) -> Result<(), McpError> {
    let (serial, port) = (target.id.clone(), target.port);
    // the bring-up forwards the port, which takes it from the device it reaches
    if let Some(why) = another_s_port(port, &serial, &ask_android(port)) {
        return Err(McpError::internal_error(why, None));
    }
    let root =
        std::env::current_dir().map_err(|e| McpError::internal_error(format!("cwd: {e}"), None))?;
    let options = UpOptions {
        timeout_secs: up_timeout_secs(ANDROID_UP_TIMEOUT_SECS)
            .map_err(|e| McpError::internal_error(format!("runner up: {e}"), None))?,
        force: false,
        take_over: false,
        app: bundle,
        relaunch: true,
    };
    let serial_up = serial.clone();
    let runtime = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        runtime.block_on(smix_capsule::bring_up::bring_up(
            &smix_target::Host::open(&root),
            &root,
            &serial_up,
            port,
            smix_capsule::bring_up::RunnerRequest::Android(options),
            |_| async { Ok(()) },
        ))
    })
    .await
    .map_err(|e| McpError::internal_error(format!("runner up panicked: {e}"), None))?
    .map_err(|e| McpError::internal_error(format!("runner up: {e}"), None))?;
    if let Verdict::Refuse { reason } = decide(port, Some(&serial), &ask_android(port)) {
        return Err(McpError::internal_error(
            format!("runner up: port {port} is not this device's: {reason}"),
            None,
        ));
    }
    Ok(())
}
