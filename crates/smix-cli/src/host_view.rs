//! What simctl lists on this host, from this command's one look.

use smix_simctl::{DeviceControlError, SimctlDevice};

/// The simulators simctl listed the first time this command asked, or
/// what stopped it.
pub(crate) async fn simulators() -> Result<&'static [SimctlDevice], &'static DeviceControlError> {
    crate::host::host().simulators()
}

/// UDIDs of the simulators booted at that look, upper-cased, or what
/// stopped it; none on a machine with no `xcrun`.
pub(crate) async fn booted() -> Result<Vec<String>, &'static DeviceControlError> {
    crate::host::host().booted()
}
