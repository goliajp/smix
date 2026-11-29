//! `smix sim list`: every simulator and Android device this host can see.

use smix_simctl::{DeviceControlError, SimctlDevice};

use crate::{CliError, android_devices, may_ask_release};

mod form_factor;

pub(crate) async fn cmd_sim_list(json: bool) -> Result<(), CliError> {
    let devices: &[SimctlDevice] = match crate::host_view::simulators().await {
        Ok(d) => d,
        // A host with no Xcode has no simulators to list, and its Android
        // devices are still there: the whole command used to fail here
        // before it reached them.
        Err(e) if no_xcrun(&e) => {
            eprintln!("no Xcode on this host (xcrun not found), so no iOS simulators are listed");
            &[]
        }
        Err(e) => return Err(CliError::Other(e.to_string())),
    };
    let android = android_devices();
    let outside = crate::fence::unanswered::unanswered(
        devices
            .iter()
            .filter(|d| d.state == "Booted")
            .map(|d| d.udid.as_str())
            .chain(
                android
                    .iter()
                    .filter(|a| crate::fence::unanswered::is_running_emulator(&a.serial, &a.state))
                    .map(|a| a.serial.as_str()),
            ),
    );
    let is_outside = |id: &str| outside.iter().any(|o| o.eq_ignore_ascii_case(id));
    if json {
        let mut all: Vec<serde_json::Value> = Vec::new();
        for d in devices {
            let mut v =
                serde_json::to_value(d).map_err(|e| CliError::Other(format!("serialize: {e}")))?;
            if let Some(obj) = v.as_object_mut() {
                obj.insert("platform".into(), "ios".into());
                obj.insert("startedOutsideSmix".into(), is_outside(&d.udid).into());
                if let Some(form) = form_factor::of_simulator(&d.device_type_identifier) {
                    obj.insert("formFactor".into(), form.into());
                }
            }
            all.push(v);
        }
        for a in &android {
            let mut row = serde_json::json!({
                "platform": "android",
                "udid": a.serial,
                "name": if a.model.is_empty() { a.serial.clone() } else { a.model.clone() },
                "state": a.state,
                "release": a.release,
                "registered": a.registered,
                "startedOutsideSmix": is_outside(&a.serial),
            });
            // only a device smix may ask, and only while adb can reach it
            if may_ask_release(&a.serial, a.registered)
                && a.state == "device"
                && let Some(form) = form_factor::of_android(&a.serial)
            {
                row["formFactor"] = form.into();
            }
            all.push(row);
        }
        let out = serde_json::to_string_pretty(&all)
            .map_err(|e| CliError::Other(format!("serialize: {e}")))?;
        println!("{}", out);
        return Ok(());
    }
    // Compact human-readable table.
    println!("{:<40} {:<28} {:<10} RUNTIME", "UDID", "NAME", "STATE");
    for d in devices {
        let runtime_short = d
            .runtime_identifier
            .rsplit('.')
            .next()
            .unwrap_or(d.runtime_identifier.as_str());
        println!(
            "{:<40} {:<28} {:<10} {runtime_short}",
            d.udid, d.name, d.state
        );
    }
    for a in &android {
        let name = if a.model.is_empty() {
            a.serial.as_str()
        } else {
            a.model.as_str()
        };
        let release = if !may_ask_release(&a.serial, a.registered) {
            "Android (not registered; smix does not address it)".to_string()
        } else if a.release.is_empty() {
            "Android".to_string()
        } else {
            format!("Android-{}", a.release)
        };
        println!("{:<40} {:<28} {:<10} {release}", a.serial, name, a.state);
    }
    if let Some(report) = crate::fence::unanswered::report(&outside) {
        println!("\n{report}");
    }
    Ok(())
}

/// Whether `simctl` could not be run because `xcrun` is not installed.
fn no_xcrun(e: &DeviceControlError) -> bool {
    matches!(e, DeviceControlError::Spawn(io) if io.kind() == std::io::ErrorKind::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_xcrun_is_a_host_without_xcode() {
        let e = DeviceControlError::Spawn(std::io::Error::from(std::io::ErrorKind::NotFound));
        assert!(no_xcrun(&e));
    }

    #[test]
    fn any_other_failure_to_start_it_is_still_an_error() {
        let e =
            DeviceControlError::Spawn(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert!(!no_xcrun(&e));
    }
}
