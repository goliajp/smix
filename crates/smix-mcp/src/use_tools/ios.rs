//! `smix_use` on an iOS simulator: whether this server already drives it,
//! and bringing its runner up.

use rmcp::ErrorData as McpError;
use smix_mcp::Target;

/// Whether the runner on `port` goes on driving, for `bundle` when named.
///
/// # Errors
///
/// A runner that answers `/health` while its session cannot be used.
pub(super) fn already_driving(port: u16, bundle: Option<&str>) -> Result<bool, McpError> {
    // health-decider: whether this server is already driving the
    // device the caller named, and can go on driving it.
    if smix_capsule::health_ok(port) {
        // `/health` answering is not the same as the session working:
        // it is a closure over a boot date and never touches the app
        // binding, so a reinstall leaves it saying 200 while every
        // real call fails. Saying "already driving" there hands the
        // agent a device it cannot drive.
        // Named when the caller named one. This tool is the case the
        // naming was written for: the session on this port may have
        // been brought up by somebody else, so "some app is drivable"
        // and "the app you asked for is drivable" are not the same
        // answer.
        if let Some(why) = smix_capsule::runner::probe_session_for(port, bundle).unusable_because()
        {
            return Err(McpError::internal_error(
                format!(
                    "the runner on port {port} answers /health, but its session \
                     is not usable: {why}. That happens when the app is \
                     reinstalled or terminated out from under the runner.\n\
                     Recover it in place, then use this tool again:\n  \
                     smix runner cycle"
                ),
                None,
            ));
        }
        return Ok(true);
    }
    Ok(false)
}

/// Bring the runner up on `target` for `bundle`, booting the simulator if
/// it is off.
///
/// # Errors
///
/// What stopped the runner, or whose port it came up on.
pub(super) async fn bring_up(target: &Target, bundle: Option<String>) -> Result<(), McpError> {
    let (udid, port) = (target.id.clone(), target.port);
    // Waits for the device to finish booting: a runner started on one
    // still coming up exits with status 65 and no test run. And the
    // boot is recorded, by the rule `smix sim boot` uses — ours only if
    // it was off — so `smix down` turns off what this turned on and
    // nothing else.
    let root =
        std::env::current_dir().map_err(|e| McpError::internal_error(format!("cwd: {e}"), None))?;
    let udid_up = udid.clone();
    let runtime = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        let request = smix_capsule::bring_up::RunnerRequest::Apple {
            target: smix_capsule::runner::RunnerTarget::Simulator,
            bundle: bundle.as_deref(),
            project: None,
            options: Default::default(),
        };
        runtime.block_on(smix_capsule::bring_up::bring_up(
            &smix_target::Host::open(&root),
            &root,
            &udid_up,
            port,
            request,
            |_| async { Ok(()) },
        ))
    })
    .await
    .map_err(|e| McpError::internal_error(format!("runner up panicked: {e}"), None))?
    .map_err(|e| McpError::internal_error(format!("runner up: {e}"), None))?;

    // `up` has just built the forward, so this is the one moment on
    // the lazy path where asking who holds the port is both
    // meaningful and answerable — at server startup nobody holds it
    // yet, and warning there would fire every session until it
    // taught everyone to ignore it.
    use smix_sdk::port_owner::{Verdict, ask_ios, decide};
    if let Verdict::Refuse { reason } = decide(port, Some(udid.as_str()), &ask_ios(port)) {
        return Err(McpError::internal_error(
            format!("runner up: port {port} is not this device's: {reason}"),
            None,
        ));
    }
    Ok(())
}
