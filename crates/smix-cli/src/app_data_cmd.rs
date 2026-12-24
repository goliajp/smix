//! An app's data: `smix sim uninstall` takes the app and its data off,
//! `smix sim clear-data` empties the data and leaves the app installed.

use crate::outcome::{Device, Outcome, Verified, changes};
use crate::sim_read_back;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_simctl::registry::DeviceKind;

/// Empty an app's data and leave it installed: its files, its
/// preferences and, on Android, its permission grants.
///
/// A simulator app that is running is stopped first. Refused on a
/// physical device until `smix sim allow-destructive`, and on an
/// iPhone altogether: uninstall it and install it again.
#[derive(clap::Args, Debug)]
pub struct ClearDataArgs {
    /// Which device, by UDID, serial or registry alias.
    #[arg(long)]
    pub device: String,
    /// The app whose data goes, by bundle id or package name.
    #[arg(long)]
    pub app: String,
}

pub async fn uninstall(device: &str, app: &str) -> Result<(), crate::CliError> {
    let udid = crate::resolve_device(device)?;
    let control = crate::device_control_for(crate::device_kind_of(device), &udid);
    crate::with_device_lease(control.as_ref(), &udid, |leased| async move {
        leased.uninstall(app).await?;
        Ok(((), leased))
    })
    .await?;
    println!("uninstalled: {app} on {udid}");
    let kind = crate::device_kind_of(device);
    let verified = sim_read_back::installed(kind, &udid, app, false).await;
    changes::SIM_UNINSTALL
        .done(sim_read_back::device(device, &udid), verified)
        .print();
    Ok(())
}

/// The result of emptying an app's data: `left` is what remains of a
/// simulator app's sandbox, `None` where nothing reads it, and `prefs`
/// whether the simulator still answers with preferences of the app.
fn cleared(
    acted_on: Option<Device>,
    left: Option<Result<Vec<String>, String>>,
    prefs: Result<bool, String>,
) -> Outcome {
    let verified = match left {
        None => return changes::SIM_CLEAR_DATA.unread(acted_on),
        Some(Ok(left)) if left.is_empty() => match prefs {
            Ok(false) => Verified::read_as_asked(&left),
            Ok(true) => Verified::differs(
                Cause::Device,
                ReadValue::of(serde_json::json!({"preferences": true})),
                "the simulator still answers with preferences of the app".to_string(),
            ),
            Err(e) => Verified::unread(format!(
                "whether the simulator still holds preferences of the app was not read: {e}"
            )),
        },
        Some(Ok(left)) => Verified::differs(
            Cause::Device,
            ReadValue::of(serde_json::json!({"paths": left})),
            format!("still on disk: {}", left.join(", ")),
        ),
        Some(Err(e)) => Verified::unread(format!("the read back failed: {e}")),
    };
    changes::SIM_CLEAR_DATA.read(acted_on, verified)
}

pub async fn clear(args: ClearDataArgs) -> Result<(), crate::CliError> {
    let kind = crate::device_kind_of(&args.device);
    let udid = crate::resolve_device(&args.device)?;
    let control = crate::device_control_for(kind, &udid);
    let app = args.app.as_str();
    let id = udid.as_str();
    crate::with_device_lease(control.as_ref(), id, |leased| async move {
        // a running app holds its defaults in memory and writes them back
        // into the emptied container; `pm clear` stops the app itself
        if kind == DeviceKind::Simulator {
            let simctl = smix_simctl::SimctlClient::new();
            if simctl.app_is_running(id, app).await? {
                simctl.terminate(id, app).await?;
            }
        }
        leased.clear_app_sandbox(app).await?;
        Ok(((), leased))
    })
    .await?;
    println!("cleared: {app} on {udid}");
    let acted_on = sim_read_back::device(&args.device, &udid);
    let (left, prefs) = match kind {
        DeviceKind::Simulator => {
            let simctl = smix_simctl::SimctlClient::new();
            let left = simctl.app_sandbox_remains(&udid, app).await;
            let prefs = simctl.app_prefs_remain(&udid, app).await;
            (
                Some(left.map_err(|e| e.to_string())),
                prefs.map_err(|e| e.to_string()),
            )
        }
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid | DeviceKind::PhysicalIos => {
            (None, Ok(false))
        }
    };
    cleared(acted_on, left, prefs).print();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::held::{devices, held};

    /// Every kind of device with a sandbox read as empty, as holding
    /// something, not read, and with nothing to read it.
    #[test]
    fn every_clear_ends_in_a_result_whatever_was_left() {
        let lefts = || {
            [
                None,
                Some(Ok(Vec::new())),
                Some(Ok(vec!["Documents/a.db".to_string(), String::new()])),
                Some(Err("the container has no path".to_string())),
            ]
        };
        let (mut built, mut as_asked) = (0, 0);
        for device in devices().into_iter().map(Some).chain([None]) {
            for left in lefts() {
                let yes = matches!(&left, Some(Ok(left)) if left.is_empty());
                let at = format!("{device:?} {left:?}");
                let device = device.clone();
                held("sim clear-data", yes, &at, || {
                    cleared(device.clone(), left.clone(), Ok(false))
                });
                for prefs in [Ok(true), Err("no answer".to_string())] {
                    held("sim clear-data", false, &at, || {
                        cleared(device.clone(), left.clone(), prefs.clone())
                    });
                }
                built += 1;
                as_asked += usize::from(yes);
            }
        }
        assert_eq!(built, 5 * 4);
        assert_eq!(as_asked, 5);
    }

    #[test]
    fn a_sandbox_still_holding_paths_fails_the_clear() {
        let result = cleared(
            None,
            Some(Ok(vec!["Library/Preferences/a.plist".into()])),
            Ok(false),
        );
        crate::outcome::held::result_fails_on_what_it_read(result, "sim clear-data");
    }

    #[test]
    fn preferences_the_simulator_still_answers_with_fail_the_clear() {
        let result = cleared(None, Some(Ok(Vec::new())), Ok(true));
        crate::outcome::held::result_fails_on_what_it_read(result, "sim clear-data");
    }
}
