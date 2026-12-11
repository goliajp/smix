//! Which devices adb has, and which AVD each emulator is.

use crate::{AdbClient, adb_path, parse_devices_stdout};

/// Ready serials in server order, or `None` when the listing is unavailable
/// or malformed. This query does not contact any of the devices it lists.
pub fn ready_serials() -> Option<Vec<String>> {
    let mut adb = crate::std_command().ok()?;
    let out = adb.arg("devices").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let ready = kept(&String::from_utf8_lossy(&out.stdout), READY)?;
    Some(ready.into_iter().map(|device| device.serial).collect())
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
                let out = std::process::Command::new(&bin)
                    .arg("devices")
                    .output()
                    .ok()?;
                if !out.status.success() {
                    return None;
                }
                String::from_utf8_lossy(&out.stdout).into_owned()
            }
        };
        Some(
            kept(&listed, keep)?
                .into_iter()
                .map(|d| {
                    let avd = d
                        .serial
                        .strip_prefix("emulator-")
                        .and_then(|port| avd_name_of(&bin, &d.serial, port));
                    ListedDevice {
                        serial: d.serial,
                        state: d.state,
                        avd,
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
}

/// Listed in any state: the device is on this machine.
const HERE: fn(&str) -> bool = |_| true;
/// Listed as `device`: adb will carry commands to it.
const READY: fn(&str) -> bool = |state| state == "device";

/// The rows of `adb devices` whose state `keep` accepts.
fn kept(listed: &str, keep: fn(&str) -> bool) -> Option<Vec<crate::AdbDevice>> {
    let devices = parse_devices_stdout(listed).ok()?;
    Some(devices.into_iter().filter(|d| keep(&d.state)).collect())
}

/// The AVD the emulator `serial` runs, from its console on `port`; through
/// `adb emu` when the console will not answer this process (a token it
/// cannot read, a console that is not where the serial says).
fn avd_name_of(bin: &std::path::Path, serial: &str, port: &str) -> Option<String> {
    if let Some(name) = port
        .parse()
        .ok()
        .and_then(|p| crate::server::console_avd_name(p).ok())
    {
        return Some(name);
    }
    std::process::Command::new(bin)
        .args(["-s", serial, "emu", "avd", "name"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
            let name = lines.next()?;
            if name == "OK"
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            {
                return None;
            }
            match (lines.next(), lines.next()) {
                (None | Some("OK"), None) => Some(name.to_owned()),
                _ => None,
            }
        })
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
