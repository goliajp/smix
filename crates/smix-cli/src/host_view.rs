//! What simctl lists on this host, read once per command.
//!
//! A device verb first compares the ledgers with what is here
//! (`departures`), then lists or looks up devices itself; each asked
//! `xcrun simctl list devices -j` on its own, 0.1–0.3 s apiece. One
//! command is one look at the host. Only reads share it: a command that
//! boots, shuts down or erases asks simctl again after acting, and a
//! long-running wait asks simctl directly.

use smix_simctl::{DeviceControlError, SimctlClient, SimctlDevice};
use tokio::sync::OnceCell;

static SIMULATORS: OnceCell<Result<Vec<SimctlDevice>, DeviceControlError>> = OnceCell::const_new();

/// The simulators simctl listed the first time this command asked, or
/// what stopped it.
pub(crate) async fn simulators() -> Result<&'static [SimctlDevice], &'static DeviceControlError> {
    SIMULATORS
        .get_or_init(|| async { SimctlClient::new().list_devices().await })
        .await
        .as_deref()
}

/// UDIDs of the simulators that were booted at that look, upper-cased;
/// empty when simctl could not be asked.
pub(crate) async fn booted() -> Vec<String> {
    simulators()
        .await
        .map(|ds| {
            ds.iter()
                .filter(|d| d.state == "Booted")
                .map(|d| d.udid.to_uppercase())
                .collect()
        })
        .unwrap_or_default()
}
