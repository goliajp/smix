//! How `smix sim launch` reads whether the app expected in front is there:
//! the SDK's launch read, asked with the device's runner when one is up.

use smix_driver::looked::Unverified;
use smix_sdk::lifecycle_read::{self, Asked, Drew, LaunchRead};
use smix_simctl::registry::DeviceKind;

/// Read the launch back, before it is said. The runner is the one smix
/// brought up for the device; a ledger that could not be read leaves the
/// read unmade.
pub(super) async fn read_back(
    device: &str,
    kind: DeviceKind,
    id: &str,
    app: &str,
    front: &str,
    drew: Drew,
) -> Result<LaunchRead, Unverified> {
    let port = crate::runner_target::recorded_runner_port(device).map_err(|e| {
        Unverified::unread(format!(
            "whether a runner is up for the device could not be read: {e}"
        ))
    })?;
    let runner = port.map(crate::runner_target::runner_client);
    let asked = Asked::of(id, kind, app, runner.as_ref())
        .in_front(front)
        .drew(drew);
    Ok(lifecycle_read::launched(&asked).await)
}
