//! The screen: `smix sim lock` turns it off, which locks it when the device
//! has a lock screen; `wake` and `stay-awake` turn it on and keep it on.

use smix_simctl::SimctlClient;
use smix_simctl::registry::DeviceKind;
use std::time::{Duration, Instant};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct LockArgs {
    /// Which simulator or emulator, by UDID, serial or registry alias.
    #[arg(long)]
    pub device: String,
}

/// Turning the screen off ends what anyone is doing on the device, so it
/// goes through the device's lease, as `wake` and `stay-awake` do.
pub async fn run(simctl: &SimctlClient, args: LockArgs) -> Result<(), crate::CliError> {
    let kind = crate::device_kind_of(&args.device);
    if kind == DeviceKind::Simulator {
        let udid = crate::resolve_device(&args.device)?;
        let locked =
            crate::device_for::holding(kind, &udid, async { Ok(simctl.lock(&udid).await?) })
                .await?;
        let word = if locked { "locked" } else { "already locked" };
        println!("lock: {udid} {word}");
        return Ok(());
    }
    let serial = crate::resolve_android_serial(&args.device)?;
    crate::device_for::holding(kind, &serial, sleep(&serial)).await
}

async fn sleep(serial: &str) -> Result<(), crate::CliError> {
    use smix_adb::Wakefulness;
    let adb = smix_adb::AdbClient::new();
    let failed = |e: smix_adb::AdbError| crate::CliError::Other(e.to_string());
    adb.sleep_screen(serial).await.map_err(failed)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        // A read begun before the deadline still counts.
        let looked = Instant::now();
        let reason = match adb.wakefulness(serial).await.map_err(failed)? {
            Some(Wakefulness::Asleep | Wakefulness::Dozing) => {
                if adb.lock_screen_disabled(serial).await.map_err(failed)? {
                    println!("lock: {serial} screen off (it has no lock screen)");
                    return Ok(());
                }
                match adb.keyguard_showing(serial).await.map_err(failed)? {
                    Some(true) => {
                        println!("lock: {serial} locked");
                        return Ok(());
                    }
                    Some(false) => "the keyguard is still hidden",
                    None => "Android did not report whether the keyguard is showing",
                }
            }
            Some(Wakefulness::Awake) => "the screen is still on",
            None => "Android did not report a recognized wakefulness state",
        };
        if looked >= deadline {
            return Err(crate::CliError::Other(format!(
                "{serial}: {reason} 5 s after being put to sleep"
            )));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub async fn wake(device: &str) -> Result<(), crate::CliError> {
    let serial = crate::resolve_android_serial(device)?;
    let control = smix_sdk::android_device::AndroidDeviceControl::new();
    crate::with_device_lease(&control, &serial, |leased| async move {
        leased.wake().await?;
        Ok(((), leased))
    })
    .await?;
    println!(
        "wake: {serial} screen is on \
         (a passcode lock is untouched — this lights the screen, it does not unlock)"
    );

    Ok(())
}

pub async fn stay_awake(device: &str, state: bool) -> Result<(), crate::CliError> {
    let serial = crate::resolve_android_serial(device)?;
    let control = smix_sdk::android_device::AndroidDeviceControl::new();
    crate::with_device_lease(&control, &serial, |leased| async move {
        leased.set_stay_awake(state).await?;
        Ok(((), leased))
    })
    .await?;
    let worded = if state { "on" } else { "off" };
    println!(
        "stay-awake: {serial} {worded} \
         (a device setting — it outlives this run until set back)"
    );

    Ok(())
}
