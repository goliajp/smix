//! simctl's device list: one parser, read in either world.

use serde::Deserialize;

use crate::{DeviceControlError, SimctlDevice};

/// `xcrun simctl list devices -j` flattened, every device with the runtime
/// it was created against.
///
/// # Errors
///
/// [`DeviceControlError::Malformed`] when the text is not simctl's JSON.
pub fn parse(raw: &str) -> Result<Vec<SimctlDevice>, DeviceControlError> {
    #[derive(Deserialize)]
    struct Wrap {
        devices: std::collections::BTreeMap<String, Vec<RawDevice>>,
    }
    #[derive(Deserialize)]
    struct RawDevice {
        udid: String,
        name: String,
        state: String,
        #[serde(rename = "isAvailable", default)]
        is_available: bool,
        #[serde(rename = "deviceTypeIdentifier", default)]
        device_type_identifier: String,
    }
    let w: Wrap = serde_json::from_str(raw).map_err(|e| DeviceControlError::Malformed {
        subcommand: "list devices".into(),
        detail: e.to_string(),
    })?;
    Ok(w.devices
        .into_iter()
        .flat_map(|(runtime_id, devices)| {
            devices.into_iter().map(move |d| SimctlDevice {
                udid: d.udid,
                name: d.name,
                state: d.state,
                is_available: d.is_available,
                device_type_identifier: d.device_type_identifier,
                runtime_identifier: runtime_id.clone(),
            })
        })
        .collect())
}

/// How long the device list may take. simctl answers through
/// CoreSimulator, which is slow while a simulator boots: on a CI runner
/// minutes after its first boot, the list took more than the 10 s a
/// process table is given, and every command that asked found no
/// simulators at all.
const LIST_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The device list read without an async runtime, for callers that resolve
/// a device before they have one, with the host-tool time limit.
///
/// # Errors
///
/// [`DeviceControlError::Spawn`] when `xcrun` cannot be run or gives no
/// answer in time, [`DeviceControlError::Malformed`] for an answer that is
/// not the device list.
pub fn list_blocking() -> Result<Vec<SimctlDevice>, DeviceControlError> {
    let out = smix_lease::query::query_within(
        std::process::Command::new("xcrun").args(["simctl", "list", "devices", "-j"]),
        LIST_LIMIT,
    )?;
    if !out.status.success() {
        return Err(DeviceControlError::Malformed {
            subcommand: "list devices".into(),
            detail: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        });
    }
    parse(&String::from_utf8_lossy(&out.stdout))
}
