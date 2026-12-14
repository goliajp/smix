//! Which devices adb has, and which AVD each emulator is.

use crate::bounded::SERVER_BOUND;
use crate::{AdbClient, AdbError, adb_path, parse_devices_stdout};

/// Ready serials in server order. This query does not contact any of the
/// devices it lists.
///
/// # Errors
///
/// adb gave no list, or one that is malformed. [`AdbError::TimedOut`] is
/// an adb that runs here and did not say what it has.
pub fn ready_serials() -> Result<Vec<String>, AdbError> {
    let ready = kept(&crate::listing::server_list(&[])?, READY)?;
    Ok(ready.into_iter().map(|device| device.serial).collect())
}

/// Why it could not be said whether an AVD is running.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AvdUnknown {
    /// adb gave no list of devices.
    #[error("adb could not be asked which emulators are running")]
    AdbNotAsked,
    /// An emulator is listed and does not say which AVD it is.
    #[error("adb lists {serial} but its AVD name is unknown")]
    Unnamed {
        /// The emulator's serial.
        serial: String,
    },
}

impl AdbClient {
    /// Every running emulator paired with the AVD it is running.
    ///
    /// Synchronous because the callers are resolution paths, which run
    /// before anything has a device to await on; `adb devices` plus one
    /// console question per emulator measured 17 ms each on this machine.
    ///
    /// An emulator that does not answer with a name is **left out**
    /// rather than entered under an empty one. "It did not say" and "it
    /// is called nothing" are different facts, and the second one would
    /// match a row whose identity is missing — turning two unknowns into
    /// a confident wrong answer.
    pub fn live_emulators(&self) -> Vec<(String, String)> {
        self.listed(READY)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(serial, avd)| Some((serial, avd?)))
            .collect()
    }

    /// Every device adb lists, in any state, each emulator with the AVD it
    /// answers as or why that could not be read. `None` when adb could not
    /// be asked at all.
    pub fn listed_devices(&self) -> Option<Vec<ListedDevice>> {
        self.rows(HERE)
    }

    /// Every device adb lists, in any state, each emulator paired with the
    /// AVD it answers as when it will say. `None` when adb could not be
    /// asked at all.
    ///
    /// Any state, because the answer is read as "is this device still
    /// here": an emulator restoring its boot snapshot is listed `offline`
    /// for a moment, and a device listed at all has not left.
    ///
    /// The `None` is the point. [`Self::live_emulators`] answers an empty
    /// list both when nothing is running and when there is no adb to ask,
    /// which is harmless for resolving a name and wrong for judging that
    /// a device has left: a machine without adb on its PATH would record
    /// every emulator it ever had as gone.
    pub fn live_devices(&self) -> Option<Vec<(String, Option<String>)>> {
        self.listed(HERE)
    }

    /// Whether a particular AVD is present, including offline emulators.
    /// An unidentified emulator may be the requested AVD.
    pub fn avd_is_running(&self, name: &str) -> Result<bool, AvdUnknown> {
        let live = self.live_devices().ok_or(AvdUnknown::AdbNotAsked)?;
        if live.iter().any(|(_, avd)| avd.as_deref() == Some(name)) {
            return Ok(true);
        }
        if let Some((serial, _)) = live
            .iter()
            .find(|(serial, avd)| serial.starts_with("emulator-") && avd.is_none())
        {
            return Err(AvdUnknown::Unnamed {
                serial: serial.clone(),
            });
        }
        Ok(false)
    }

    /// Every emulator adb lists, in whatever state it gives, with the AVD
    /// each answers as when it will say. `None` when adb could not be
    /// asked at all.
    pub fn listed_emulators(&self) -> Option<Vec<ListedDevice>> {
        let mut rows = self.rows(HERE)?;
        rows.retain(|row| row.serial.starts_with("emulator-"));
        Some(rows)
    }

    fn listed(&self, keep: fn(&str) -> bool) -> Option<Vec<(String, Option<String>)>> {
        let rows = self.rows(keep)?;
        Some(rows.into_iter().map(|row| (row.serial, row.avd)).collect())
    }

    fn rows(&self, keep: fn(&str) -> bool) -> Option<Vec<ListedDevice>> {
        let bin = self
            .binary
            .as_deref()
            .map_or_else(|| adb_path().0.clone(), std::path::PathBuf::from);
        if self.usable().is_err() {
            return None;
        }
        let _span = smix_timing::span("adb live devices (devices + emu avd name each)");
        // asked of the server's socket; with no server up, the client
        // starts one
        let listed = match crate::server::host_query("host:devices") {
            Ok(text) => text,
            Err(_) => {
                let out = crate::bounded::read_within(
                    std::process::Command::new(&bin).arg("devices"),
                    SERVER_BOUND,
                )?;
                if !out.status.success() {
                    return None;
                }
                String::from_utf8_lossy(&out.stdout).into_owned()
            }
        };
        Some(
            kept(&listed, keep)
                .ok()?
                .into_iter()
                .map(|d| {
                    let read = d
                        .serial
                        .strip_prefix("emulator-")
                        .map(|port| crate::avd_name::avd_name_of(&bin, &d.serial, port));
                    let (avd, name_unread) = match read {
                        None => (None, None),
                        Some(Ok(name)) => (Some(name), None),
                        Some(Err(why)) => (None, Some(why)),
                    };
                    ListedDevice {
                        serial: d.serial,
                        state: d.state,
                        avd,
                        name_unread,
                    }
                })
                .collect(),
        )
    }
}

/// One row of `adb devices`, with the AVD an emulator answered as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedDevice {
    /// The serial adb lists it under.
    pub serial: String,
    /// The state adb gives it: `device`, `offline`, `unauthorized`, …
    pub state: String,
    /// The AVD an emulator's console named; `None` when it did not say,
    /// and for a device that is not an emulator.
    pub avd: Option<String>,
    /// Why an emulator's AVD name could not be read: `Some` exactly when
    /// the row is an emulator's and `avd` is `None`.
    pub name_unread: Option<crate::NameUnread>,
}

/// Listed in any state: the device is on this machine.
const HERE: fn(&str) -> bool = |_| true;
/// Listed as `device`: adb will carry commands to it.
const READY: fn(&str) -> bool = |state| state == "device";

/// The rows of `adb devices` whose state `keep` accepts.
fn kept(listed: &str, keep: fn(&str) -> bool) -> Result<Vec<crate::AdbDevice>, AdbError> {
    let devices = parse_devices_stdout(listed)?;
    Ok(devices.into_iter().filter(|d| keep(&d.state)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = "List of devices attached\nemulator-6610\toffline\nemulator-6554\tdevice\nR5CT\tunauthorized\n";

    fn serials(keep: fn(&str) -> bool) -> Vec<String> {
        kept(LISTED, keep)
            .unwrap()
            .into_iter()
            .map(|d| d.serial)
            .collect()
    }

    #[test]
    fn an_emulator_restoring_its_snapshot_is_still_here() {
        assert_eq!(serials(HERE), ["emulator-6610", "emulator-6554", "R5CT"]);
    }

    #[test]
    fn only_a_device_in_the_device_state_takes_commands() {
        assert_eq!(serials(READY), ["emulator-6554"]);
    }
}
