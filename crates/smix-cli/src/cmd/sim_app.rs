//! The sim-app family: install, launch and inspect the app under test on a device.

use crate::CliError;
use crate::SimAction;
use crate::app_data_cmd;
use crate::device_for::device_control_for;
use crate::device_kind_of;
use crate::notification_cmd;
use crate::outcome::{Verified, changes, fields};
use crate::permission_cmd;
use crate::push_cmd;
use crate::resolve_android_serial;
use crate::resolve_device;
use crate::sim_crashes;
use crate::sim_launch;
use crate::sim_read_back;
use crate::terminate_cmd;
use crate::with_device_lease;
use smix_simctl::SimctlClient;
use std::process::ExitCode;
pub(crate) async fn sim(simctl: SimctlClient, action: SimAction) -> Result<ExitCode, CliError> {
    match action {
        SimAction::Launch {
            device,
            app: bundle_id,
            front,
            child_env,
            launch_args,
        } => {
            let child_env: Vec<_> = child_env.into_iter().map(|(k, v)| (k, v.0)).collect();
            let launched = sim_launch::launch(
                &simctl,
                &device,
                &bundle_id,
                front.as_deref(),
                &child_env,
                &launch_args,
            )
            .await?;
            let acted_on = sim_read_back::device(&device, &launched.id);
            match launched.read {
                Ok(read) => launch_said(acted_on, read),
                Err(not) => changes::SIM_LAUNCH.done(acted_on, not.into()),
            }
            .print();
        }
        SimAction::Terminate(args) => terminate_cmd::run(args).await?,
        SimAction::Install { device, app_path } => {
            let udid = resolve_device(&device)?;
            let kind = device_kind_of(&device);
            let control = device_control_for(kind, &udid);
            // Who was in front before the payload lands.
            //
            // A reinstall ends the running copy of the app it
            // replaces -- `adb install -r` always has -- and
            // nothing said so. A consumer installed over the app
            // they were driving, found the next step reading the
            // launcher, and concluded the install had taken the
            // runner down. The runner was fine; their app was
            // gone. Read rather than assumed, and printed only
            // when it really happened: a line every install
            // carries is a line readers learn to skip.
            let before = control.frontmost_app(&udid).await.ok().flatten();
            let placed = sim_read_back::before_install(kind, &udid).await;
            control
                .install(&udid, &app_path.display().to_string())
                .await?;
            println!("installed: {} on {udid}", app_path.display());
            let acted_on = sim_read_back::device(&device, &udid);
            match sim_read_back::after_install(kind, &udid, &app_path, placed).await {
                Ok(app) => changes::SIM_INSTALL
                    .done(acted_on, Verified::read_as_asked(&app))
                    .after(&fields!({ "app": app })),
                Err(not) => changes::SIM_INSTALL.done(acted_on, not.into()),
            }
            .print();
            if let Some(was) = before {
                let after = control.frontmost_app(&udid).await.ok().flatten();
                if after.as_ref().map(|f| &f.package) != Some(&was.package) {
                    println!(
                        "  {} was running and this reinstall stopped it — \
                         bring it back with `smix sim launch --device {device} --app {}`",
                        was.package, was.package
                    );
                }
            }
        }
        SimAction::Uninstall {
            device,
            app: bundle_id,
        } => app_data_cmd::uninstall(&device, &bundle_id).await?,
        SimAction::ClearData(args) => app_data_cmd::clear(args).await?,
        SimAction::Permission(args) => permission_cmd::run(&simctl, args).await?,
        SimAction::Push(args) => return push_cmd::run(&simctl, args).await,
        SimAction::Notification(args) => notification_cmd::run(&simctl, args).await?,
        SimAction::Frontmost { device, json } => {
            use smix_sdk::device_control::DeviceControl;
            let serial = resolve_android_serial(&device)?;
            let control = smix_sdk::android_device::AndroidDeviceControl::new();
            let front = control.frontmost_app(&serial).await?;
            match (front, json) {
                (Some(f), true) => crate::outcome::print_read_compact(
                    true,
                    &crate::outcome::fields!({ "package": f.package, "activity": f.activity }),
                ),
                (Some(f), false) => println!("frontmost: {} {}", f.package, f.activity),
                // Nothing resumed is an answer — a lock screen,
                // or a device still coming up — so it is said
                // plainly rather than left to an empty line.
                (None, true) => crate::outcome::print_read_compact(
                    true,
                    &crate::outcome::fields!({ "package": null, "activity": null }),
                ),
                (None, false) => {
                    println!("frontmost: nothing is resumed on {serial}");
                }
            }
        }
        SimAction::Crashes { device, app, json } => {
            let kind = device_kind_of(&device);
            let serial = match kind {
                smix_simctl::registry::DeviceKind::Simulator => resolve_device(&device)?,
                _ => resolve_android_serial(&device)?,
            };
            let all = device_control_for(kind, &serial)
                .crash_reports(&serial)
                .await?;
            sim_crashes::print(&all, app.as_deref(), &serial, json)?;
        }
        SimAction::Openurl { device, url } => {
            let udid = resolve_device(&device)?;
            let kind = device_kind_of(&device);
            let control = device_control_for(kind, &udid);
            control.open_url(&udid, &url).await?;
            println!("opened: {url} on {udid}");
            let opened = changes::SIM_OPENURL.done(sim_read_back::device(&device, &udid));
            match sim_read_back::front_after(kind, control.as_ref(), &udid).await {
                Some(front) => opened.after(&fields!({ "front": front })),
                None => opened,
            }
            .print();
        }
        SimAction::KeychainReset { device } => {
            let udid = resolve_device(&device)?;
            let control = smix_sdk::ios_device::IosDeviceControl::new();
            with_device_lease(&control, &udid, |leased| async move {
                leased.keychain_reset().await?;
                Ok(((), leased))
            })
            .await?;
            println!("keychain reset: {udid}");
            crate::outcome::changes::SIM_KEYCHAIN_RESET
                .done(Some(crate::outcome::Device {
                    id: udid,
                    kind: device_kind_of(&device),
                }))
                .print();
        }
        _ => unreachable!("cmd::sim routes only this family's verbs here"),
    }
    Ok(ExitCode::SUCCESS)
}

/// A launch's result from its read: the verdict, and in `after` each thing
/// the read told, whatever the verdict.
fn launch_said(
    acted_on: Option<crate::outcome::Device>,
    read: smix_sdk::lifecycle_read::LaunchRead,
) -> crate::outcome::Outcome {
    let verified = match read.verdict {
        Ok(()) => Verified::read_as_asked(&read.front),
        Err(not) => not.into(),
    };
    let mut after = serde_json::Map::new();
    let told = [
        ("running", read.running.map(Into::into)),
        ("front", read.front.map(Into::into)),
        (
            "readThrough",
            (!read.read_through.is_empty()).then(|| read.read_through.clone().into()),
        ),
        ("over", read.over.map(Into::into)),
    ];
    for (key, value) in told {
        if let Some(value) = value {
            after.insert(key.into(), value);
        }
    }
    let said = changes::SIM_LAUNCH.done(acted_on, verified);
    let said = if after.is_empty() {
        said
    } else {
        said.after(&after)
    };
    // only a verdict of in front is read once, at the look that saw it
    let said = if read.read_once {
        said.read_at(crate::outcome::read_once::ReadOnceAt::SimLaunchWithRunner)
    } else {
        said
    };
    said.looked(Some(read.took))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_driver::looked::Unverified;
    use smix_runner_wire::ReadValue;
    use smix_sdk::lifecycle_read::LaunchRead;

    fn read(verdict: Result<(), Unverified>) -> LaunchRead {
        LaunchRead {
            verdict,
            running: None,
            front: Some("com.example.other".into()),
            read_through: vec!["adb dumpsys activity"],
            over: None,
            took: std::time::Duration::from_millis(500),
            read_once: false,
        }
    }

    #[test]
    fn a_launch_read_that_differs_fails_the_launch() {
        let not = Unverified::differs(
            smix_error::Cause::App,
            ReadValue::of(serde_json::json!({ "resumed": null })),
            "no activity is resumed",
        );
        crate::outcome::held::result_fails_on_what_it_read(
            launch_said(None, read(Err(not))),
            "sim launch",
        );
    }
}
