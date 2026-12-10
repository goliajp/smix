//! `smix sim terminate` — stop an app, or end it the way the system does.

use crate::not_for_this_kind::Typed;
use crate::outcome::{Verified, changes};
use crate::sim_read_back;
use smix_sdk::device_control::DeviceControl;
use smix_simctl::registry::DeviceKind;
use std::time::{Duration, Instant};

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
}

pub async fn run(args: TerminateArgs) -> Result<(), crate::CliError> {
    let failed = |e: String| crate::CliError::Other(e);
    let kind = crate::device_kind_of(&args.device);
    let app = args.app.as_str();
    if args.reclaim && kind == DeviceKind::Emulator {
        let serial = crate::resolve_android_serial(&args.device)?;
        let (word, running) = reclaim(&serial, app).await.map_err(failed)?;
        println!("{word}: {app} on {serial}");
        // either word is said when the process list, at the last look,
        // did not have the app
        changes::SIM_TERMINATE
            .done(
                sim_read_back::device(&args.device, &serial),
                Verified::read_as_asked(&running),
            )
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
        .await
        .map_err(|e| failed(e.to_string()))?;
    println!("terminated: {app} on {udid}");
    let verified = sim_read_back::running(kind, &udid, app, false).await;
    changes::SIM_TERMINATE
        .done(sim_read_back::device(&args.device, &udid), verified)
        .print();
    Ok(())
}

async fn reclaim(serial: &str, app: &str) -> Result<(&'static str, bool), String> {
    let adb = smix_adb::AdbClient::new();
    let running = adb
        .process_running(serial, app)
        .await
        .map_err(|e| e.to_string())?;
    if !running {
        return Ok(("not running", running));
    }
    let front = smix_sdk::android_device::AndroidDeviceControl::new()
        .frontmost_app(serial)
        .await
        .map_err(|e| e.to_string())?;
    if front.is_some_and(|f| f.package == app) {
        return Err(format!(
            "{app} is in front, and the system never takes the app in front; send it to the \
             background first (`smix press-key home --device {serial}`)"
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
            .map_err(|e| e.to_string())?;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let running = adb
            .process_running(serial, app)
            .await
            .map_err(|e| e.to_string())?;
        if !running {
            return Ok(("reclaimed", running));
        }
        if looked >= deadline {
            return Err(format!(
                "{app} is still running 15 s on: the system does not reclaim an app that holds \
                 something in use, such as a foreground service"
            ));
        }
    }
}
