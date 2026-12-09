//! An app's data: `smix sim uninstall` takes the app and its data off,
//! `smix sim clear-data` empties the data and leaves the app installed.

use crate::outcome::{Verified, changes};
use crate::sim_read_back;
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

/// What is left of a simulator app's sandbox after it was emptied.
async fn sandbox_emptied(udid: &str, app: &str) -> Verified {
    match smix_simctl::SimctlClient::new()
        .app_sandbox_remains(udid, app)
        .await
    {
        Ok(left) if left.is_empty() => Verified::read_as_asked(&left),
        Ok(left) => Verified::No(format!("still on disk: {}", left.join(", "))),
        Err(e) => Verified::No(format!("the read back failed: {e}")),
    }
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
    match kind {
        DeviceKind::Simulator => changes::SIM_CLEAR_DATA
            .read(acted_on, sandbox_emptied(&udid, app).await)
            .print(),
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid | DeviceKind::PhysicalIos => {
            changes::SIM_CLEAR_DATA.unread(acted_on).print();
        }
    }
    Ok(())
}
