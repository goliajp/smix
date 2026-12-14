//! What adb and the registry say a name is.

use smix_adb::AdbError;
use smix_simctl::registry::{self, DeviceKind};

use super::{Host, Sources};
use crate::NoPlatform;

impl<S: Sources> Host<S> {
    /// Whether adb lists this serial as ready. Serials match verbatim. A
    /// machine whose adb cannot be run, or fails, answers no.
    ///
    /// # Errors
    ///
    /// [`AdbError::TimedOut`]: adb did not say in time, and the device may
    /// be there.
    pub fn adb_knows(&self, serial: &str) -> Result<bool, &AdbError> {
        match self.adb_serials() {
            Ok(listed) => Ok(listed.iter().any(|x| x == serial)),
            Err(e) if e.ran_out() => Err(e),
            Err(_) => Ok(false),
        }
    }

    /// What kind of device a name is, when anything says: the registry,
    /// else the platform itself — an emulator serial adb lists, or a UDID
    /// simctl lists. `None` when nothing does.
    ///
    /// # Errors
    ///
    /// [`NoPlatform::AdbUnanswered`] for an emulator serial nobody
    /// registered while adb did not answer in time.
    pub fn kind_of(&self, device: &str) -> Result<Option<DeviceKind>, NoPlatform> {
        if let Some(sim) = self.registered(device) {
            return Ok(Some(sim.kind));
        }
        if registry::is_emulator_serial(device) {
            let listed = self
                .adb_knows(device)
                .map_err(|e| NoPlatform::AdbUnanswered {
                    device: device.to_string(),
                    why: e.to_string(),
                })?;
            return Ok(listed.then_some(DeviceKind::Emulator));
        }
        let udid = device.to_ascii_uppercase();
        Ok((registry::is_udid(&udid) && self.simctl_knows(&udid)).then_some(DeviceKind::Simulator))
    }
}
