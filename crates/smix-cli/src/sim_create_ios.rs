//! `smix sim create --ios`: make a new simulator with simctl.
//!
//! Like the Android side, creating is all it does: the simulator is not
//! booted. It is recorded as one smix made, which is what lets `smix sim
//! delete` remove it later.

use smix_simctl::{SimctlClient, SimctlRuntime};

use crate::CliError;

/// The newest iOS runtime simctl can boot.
pub(crate) fn pick_runtime(runtimes: &[SimctlRuntime]) -> Result<&SimctlRuntime, String> {
    runtimes
        .iter()
        .filter(|r| r.is_available && r.name.starts_with("iOS"))
        .max_by_key(|r| {
            r.version
                .split('.')
                .map(|p| p.parse::<u32>().unwrap_or(0))
                .collect::<Vec<_>>()
        })
        .ok_or_else(|| {
            "simctl lists no iOS runtime that is available; install one in Xcode, or \
             pass --runtime"
                .into()
        })
}

pub(crate) async fn run(
    simctl: &SimctlClient,
    device_type: &str,
    runtime: Option<&str>,
    name: &str,
) -> Result<(), CliError> {
    if name.trim().is_empty() {
        return Err(CliError::said(
            smix_error::Cause::Flow,
            "--name is empty; give the new simulator a name",
        ));
    }
    let machine = smix_lease::store::machine_root()
        .ok_or_else(|| CliError::host("no machine directory: set HOME or SMIX_MACHINE_DIR"))?;
    let runtime = match runtime {
        Some(r) => r.to_string(),
        None => {
            let all = simctl.list_runtimes().await?;
            // this Mac has no iOS runtime installed that is available
            pick_runtime(&all)
                .map_err(CliError::host)?
                .identifier
                .clone()
        }
    };
    let udid = simctl.create_device(name, device_type, &runtime).await?;
    smix_lease::owners::created::record_created(&machine, &udid, "ios").map_err(|e| {
        let said = format!(
            "created {udid}, but could not record that smix made it ({e}), so \
             smix sim delete will refuse it; remove it with xcrun simctl delete {udid}"
        );
        CliError::record_said(&e, said)
    })?;
    let verified = crate::sim_read_back::simulator_exists(simctl, &udid, true).await;
    // before the text, whose last line is the UDID a script reads
    crate::outcome::changes::SIM_CREATE
        .done(
            Some(crate::outcome::Device {
                id: udid.clone(),
                kind: smix_simctl::registry::DeviceKind::Simulator,
            }),
            verified,
        )
        .print();
    println!("created: simulator {name} ({udid}, {device_type}, {runtime})\n{udid}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = r#"[
        {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-18-6", "name": "iOS 18.6", "version": "18.6", "isAvailable": true},
        {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-27-0", "name": "iOS 27.0", "version": "27.0", "isAvailable": false},
        {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-26-5", "name": "iOS 26.5", "version": "26.5", "isAvailable": true},
        {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-26-10", "name": "iOS 26.10", "version": "26.10", "isAvailable": true},
        {"identifier": "com.apple.CoreSimulator.SimRuntime.watchOS-27-0", "name": "watchOS 27.0", "version": "27.0", "isAvailable": true}
    ]"#;

    #[test]
    fn the_newest_available_ios_runtime_is_picked() {
        let all: Vec<SimctlRuntime> = serde_json::from_str(LISTED).unwrap();
        assert_eq!(
            pick_runtime(&all).map(|r| r.identifier.as_str()),
            Ok("com.apple.CoreSimulator.SimRuntime.iOS-26-10")
        );
    }

    #[test]
    fn no_available_ios_runtime_is_said() {
        let all: Vec<SimctlRuntime> = serde_json::from_str(LISTED).unwrap();
        let none: Vec<SimctlRuntime> = all
            .into_iter()
            .filter(|r| !r.name.starts_with("iOS"))
            .collect();
        let why = pick_runtime(&none).unwrap_err();
        assert!(why.contains("no iOS runtime"), "{why}");
    }
}
