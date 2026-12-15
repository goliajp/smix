//! What adb and the registry say a name is.

use smix_adb::AdbError;
use smix_simctl::registry::{self, DeviceKind};

use super::{Host, Sources};
use crate::NoPlatform;

impl<S: Sources> Host<S> {
    /// Whether adb lists this serial as ready. Serials match verbatim. A
    /// machine with no adb answers no.
    ///
    /// # Errors
    ///
    /// adb gave no list, and the device may be there.
    pub fn adb_knows(&self, serial: &str) -> Result<bool, &AdbError> {
        Ok(self.adb_serials()?.iter().any(|x| x == serial))
    }

    /// What kind of device a name is, when anything says: the registry,
    /// else the platform itself — an emulator serial adb lists, or a UDID
    /// simctl lists. `None` when nothing does.
    ///
    /// # Errors
    ///
    /// [`NoPlatform::AdbUnanswered`] for an emulator serial nobody
    /// registered while adb gave no list.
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
