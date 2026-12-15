//! What simctl's list says of the simulators here. A machine with no
//! `xcrun` has none, which is an answer; a list that was not read is not.

use smix_simctl::{DeviceControlError, SimctlDevice};

use super::{Host, Sources};

impl<S: Sources> Host<S> {
    /// The simulators of this machine, none where there is no `xcrun`.
    ///
    /// # Errors
    ///
    /// What stopped simctl.
    pub fn simulators_here(&self) -> Result<&[SimctlDevice], &DeviceControlError> {
        match self.simulators() {
            Err(e) if e.no_xcrun() => Ok(&[]),
            read => read,
        }
    }

    /// UDIDs of the simulators booted at the look, upper-cased.
    ///
    /// # Errors
    ///
    /// As [`Self::simulators_here`].
    pub fn booted(&self) -> Result<Vec<String>, &DeviceControlError> {
        let listed = self.simulators_here()?.iter();
        let on = listed.filter(|d| d.state == "Booted");
        Ok(on.map(|d| d.udid.to_ascii_uppercase()).collect())
    }

    /// Whether simctl lists a simulator with this UDID.
    ///
    /// # Errors
    ///
    /// As [`Self::simulators_here`].
    pub fn simctl_knows(&self, udid: &str) -> Result<bool, &DeviceControlError> {
        let mut listed = self.simulators_here()?.iter();
        Ok(listed.any(|d| d.udid.eq_ignore_ascii_case(udid)))
    }
}
