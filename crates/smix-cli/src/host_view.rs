//! What simctl lists on this host, from this command's one look.

use smix_simctl::{DeviceControlError, SimctlDevice};

/// The simulators simctl listed the first time this command asked, or
/// what stopped it.
pub(crate) async fn simulators() -> Result<&'static [SimctlDevice], &'static DeviceControlError> {
    crate::host::host().simulators()
}

/// UDIDs of the simulators booted at that look, upper-cased; empty when
/// simctl could not be asked.
pub(crate) async fn booted() -> Vec<String> {
    crate::host::host().booted()
}
