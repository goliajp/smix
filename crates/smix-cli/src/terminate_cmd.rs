//! `smix sim terminate` — stop an app, or end it the way the system does.

use crate::CliError;
use crate::not_for_this_kind::Typed;
use crate::outcome::read_once::ReadOnceAt;
use crate::outcome::{Verified, changes};
use crate::sim_read_back;
use smix_error::Cause;
use smix_sdk::device_control::DeviceControl;
use smix_simctl::registry::DeviceKind;
use std::time::{Duration, Instant};

mod by_signal;

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct TerminateArgs {
    /// Which device, by UDID or registry alias.
    #[arg(long)]
    pub device: String,
    /// The app to stop.
    #[arg(long)]
    pub app: String,
    /// End a background app the way the system does to take its memory
    /// back. On Android that leaves its notifications and lets pushes still
    /// reach it, which stopping it does not; refused while it is in front.
    /// On a simulator it is the same as without it.
    #[arg(long)]
    pub reclaim: bool,
    /// End the app with a signal, in front or in the background, and print
    /// the exit record the system made: the app then reads
    /// `REASON_SIGNALED` with status 9 in its `ApplicationExitInfo`, where
    /// stopping and reclaiming are both recorded as the user's request.
    /// Android emulators with a root shell only (an image with Google APIs
    /// and without the Play Store). It goes to the app's main process: its
    /// extra ones (`<app>:name`) are not ended.
    #[arg(
        long,
        value_name = "SIGNAL",
        ignore_case = true,
        conflicts_with = "reclaim"
    )]
    pub signal: Option<Signal>,
}

/// What `--signal` can send.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    #[value(name = "KILL")]
    Kill,
}

pub async fn run(args: TerminateArgs) -> Result<(), crate::CliError> {
    let kind = crate::device_kind_of(&args.device);
    let app = args.app.as_str();
    if let Some(Signal::Kill) = args.signal {
        return by_signal::kill(&args.device, kind, app).await;
    }
    if args.reclaim && kind == DeviceKind::Emulator {
        let serial = crate::resolve_android_serial(&args.device)?;
        let (word, running) = reclaim(&serial, app).await?;
        println!("{word}: {app} on {serial}");
        // either word is said when the process list, at the last look,
        // did not have the app
        changes::SIM_TERMINATE
            .done(
                sim_read_back::device(&args.device, &serial),
                Verified::read_as_asked(&running),
            )
            .read_at(ReadOnceAt::SimTerminateReclaim)
            .print();
        return Ok(());
    }
    if args.reclaim && kind != DeviceKind::Simulator {
        return Err(crate::CliError::not_for_this_kind(
            Typed::TerminateReclaim,
            format!(
                "--reclaim is for simulators and emulators, and {} is a phone",
                args.device
            ),
        ));
    }
    let udid = crate::resolve_device(&args.device)?;
    crate::device_control_for(kind, &udid)
        .terminate(&udid, app)
        .await?;
    println!("terminated: {app} on {udid}");
    let (verified, took) = sim_read_back::stopped(kind, &udid, app).await;
    changes::SIM_TERMINATE
        .done(sim_read_back::device(&args.device, &udid), verified)
        .read_at(if args.reclaim {
            ReadOnceAt::SimTerminateReclaim
        } else {
            ReadOnceAt::SimTerminate
        })
        .looked(took)
        .print();
    Ok(())
}

async fn reclaim(serial: &str, app: &str) -> Result<(&'static str, bool), CliError> {
    let adb = smix_adb::AdbClient::new();
    let running = adb
        .process_running(serial, app)
        .await
        .map_err(CliError::adb)?;
    if !running {
        return Ok(("not running", running));
    }
    let front = smix_sdk::android_device::AndroidDeviceControl::new()
        .frontmost_app(serial)
        .await?;
    if front.is_some_and(|f| f.package == app) {
        // the flag is valid; it is the device's present state that refuses
        return Err(CliError::said(
            Cause::Device,
            format!(
                "{app} is in front, and the system never takes the app in front; send it to \
                 the background first (`smix press-key home --device {serial}`)"
            ),
        ));
    }
    // an app that has just left the front counts as in use for a moment,
    // and `am kill` passes over it without saying so
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        // a look that began before the deadline still counts
        let looked = Instant::now();
        adb.kill_background(serial, app)
            .await
            .map_err(CliError::adb)?;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let running = adb
            .process_running(serial, app)
            .await
            .map_err(CliError::adb)?;
        if !running {
            return Ok(("reclaimed", running));
        }
        if looked >= deadline {
            // the app holds something the system will not take from it
            return Err(CliError::said(
                Cause::App,
                format!(
                    "{app} is still running 15 s on: the system does not reclaim an app that \
                     holds something in use, such as a foreground service"
                ),
            ));
        }
    }
}
