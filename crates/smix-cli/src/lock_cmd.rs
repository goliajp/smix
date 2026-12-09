//! The screen: `smix sim lock` turns it off, which locks it when the device
//! has a lock screen; `wake` and `stay-awake` turn it on and keep it on.

use crate::outcome::{Device, Fields, Verified, changes};
use smix_adb::{AdbClient, AdbError, Wakefulness};
use smix_simctl::SimctlClient;
use smix_simctl::keyboard::Locked;
use smix_simctl::registry::DeviceKind;
use std::time::{Duration, Instant};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct LockArgs {
    /// Which simulator or emulator, by UDID, serial or registry alias.
    #[arg(long)]
    pub device: String,
}

/// The screen as Android reads it after a command changed it.
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
struct Screen {
    screen: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    locked: Option<bool>,
}
impl Fields for Screen {}

/// Whether the screen is held on while charging, as read.
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
struct StayAwake {
    #[serde(rename = "stayAwake")]
    stay_awake: bool,
}
impl Fields for StayAwake {}

fn failed(e: AdbError) -> crate::CliError {
    crate::CliError::Other(e.to_string())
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
        match &locked {
            Locked::Already => println!("lock: {udid} already locked"),
            Locked::Read => println!("lock: {udid} locked"),
            Locked::NotRead(_) => println!("lock: {udid} was sent the lock button"),
        }
        simulator_locked(Device { id: udid, kind }, locked).print();
        return Ok(());
    }
    let serial = crate::resolve_android_serial(&args.device)?;
    let (after, verified) = crate::device_for::holding(kind, &serial, sleep(&serial)).await?;
    let result = changes::SIM_LOCK.done(Some(Device { id: serial, kind }), verified);
    match after {
        Some(after) => result.after(&after),
        None => result,
    }
    .print();
    Ok(())
}

/// What a simulator's lock came to: both locked answers are a read of
/// SpringBoard's lock state, before the button or within 5 s of it.
fn simulator_locked(device: Device, locked: Locked) -> crate::outcome::result::Outcome {
    match locked {
        Locked::Already | Locked::Read => changes::SIM_LOCK
            .done(Some(device), Verified::read_as_asked(&locked))
            .after(&crate::outcome::fields!({ "locked": true })),
        Locked::NotRead(why) => changes::SIM_LOCK.done(Some(device), Verified::No(why)),
    }
}

/// One look at a screen that was told to sleep: off, and whether locked,
/// or what still stands in the way.
async fn asleep(adb: &AdbClient, serial: &str) -> Result<Result<bool, &'static str>, AdbError> {
    Ok(match adb.wakefulness(serial).await? {
        Some(Wakefulness::Asleep | Wakefulness::Dozing) => {
            if adb.lock_screen_disabled(serial).await? {
                Ok(false)
            } else {
                match adb.keyguard_showing(serial).await? {
                    Some(true) => Ok(true),
                    Some(false) => Err("the keyguard is still hidden"),
                    None => Err("Android did not report whether the keyguard is showing"),
                }
            }
        }
        Some(Wakefulness::Awake) => Err("the screen is still on"),
        None => Err("Android did not report a recognized wakefulness state"),
    })
}

async fn sleep(serial: &str) -> Result<(Option<Screen>, Verified), crate::CliError> {
    let adb = AdbClient::new();
    adb.sleep_screen(serial).await.map_err(failed)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let why = loop {
        // A read begun before the deadline still counts.
        let looked = Instant::now();
        let reason = match asleep(&adb, serial).await {
            Ok(Ok(locked)) => {
                if locked {
                    println!("lock: {serial} locked");
                } else {
                    println!("lock: {serial} screen off (it has no lock screen)");
                }
                let screen = Screen {
                    screen: "off",
                    locked: Some(locked),
                };
                return Ok((Some(screen), Verified::read_as_asked(&locked)));
            }
            Ok(Err(reason)) => reason,
            Err(e) => {
                break format!("the screen could not be read after being put to sleep: {e}");
            }
        };
        if looked >= deadline {
            break format!("{reason} 5 s after being put to sleep");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    println!("lock: {serial} was told to sleep");
    Ok((None, Verified::No(why)))
}

/// How long a screen has to come on after the wake key.
const WAKES_WITHIN: Duration = Duration::from_secs(2);

/// Send the wake key, then read the power manager until it says awake:
/// the key's exit status says the event was injected, not that the screen
/// is on, and the transition takes a frame or two.
async fn woken(serial: &str) -> Result<Verified, crate::CliError> {
    let adb = AdbClient::new();
    adb.wake(serial).await.map_err(failed)?;
    let deadline = Instant::now() + WAKES_WITHIN;
    loop {
        let looked = Instant::now();
        let last = match adb.wakefulness(serial).await {
            Ok(Some(Wakefulness::Awake)) => {
                return Ok(Verified::read_as_asked(&Wakefulness::Awake));
            }
            Ok(last) => last,
            Err(e) => {
                return Ok(Verified::No(format!(
                    "the screen could not be read after the wake key: {e}"
                )));
            }
        };
        if looked >= deadline {
            return Ok(Verified::No(format!(
                "the screen did not come on within {WAKES_WITHIN:?}: dumpsys power last said {}",
                match last {
                    Some(w) => format!("mWakefulness={w:?}"),
                    // not the same as asleep: the dump could not be read
                    None => "nothing it could read".to_string(),
                }
            )));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub async fn wake(device: &str) -> Result<(), crate::CliError> {
    let serial = crate::resolve_android_serial(device)?;
    let control = smix_sdk::android_device::AndroidDeviceControl::new();
    let s = serial.clone();
    let verified = crate::with_device_lease(&control, &serial, |leased| async move {
        Ok((woken(&s).await?, leased))
    })
    .await?;
    let on = matches!(verified, Verified::Yes(_));
    if on {
        println!(
            "wake: {serial} screen is on \
             (a passcode lock is untouched — this lights the screen, it does not unlock)"
        );
    } else {
        println!("wake: {serial} was sent the wake key");
    }
    let result = changes::SIM_WAKE.done(
        Some(Device {
            id: serial,
            kind: crate::device_kind_of(device),
        }),
        verified,
    );
    if on {
        result.after(&Screen {
            screen: "on",
            locked: None,
        })
    } else {
        result
    }
    .print();
    Ok(())
}

fn on_off(state: bool) -> &'static str {
    if state { "on" } else { "off" }
}

/// What `settings get global stay_on_while_plugged_in` answered after the
/// setting was written, held against what was asked for.
fn stay_awake_read(asked: bool, read: Result<String, String>) -> (Option<StayAwake>, Verified) {
    let raw = match read {
        Ok(raw) => raw,
        Err(e) => {
            return (
                None,
                Verified::No(format!(
                    "stay_on_while_plugged_in could not be read after being set {}: {e}",
                    on_off(asked)
                )),
            );
        }
    };
    let read = smix_adb::parse_stay_awake(&raw);
    let after = read.map(|stay_awake| StayAwake { stay_awake });
    if read == Some(asked) {
        return (after, Verified::read_as_asked(&read));
    }
    let said = match raw.trim() {
        "" => "nothing",
        said => said,
    };
    (
        after,
        Verified::No(format!(
            "asked for stay-awake {} and stay_on_while_plugged_in reads {said}",
            on_off(asked)
        )),
    )
}

async fn kept_awake(
    serial: &str,
    state: bool,
) -> Result<(Option<StayAwake>, Verified), crate::CliError> {
    let adb = AdbClient::new();
    adb.set_stay_awake(serial, state).await.map_err(failed)?;
    let read = adb
        .shell(
            serial,
            &["settings", "get", "global", "stay_on_while_plugged_in"],
        )
        .await
        .map_err(|e| e.to_string());
    Ok(stay_awake_read(state, read))
}

pub async fn stay_awake(device: &str, state: bool) -> Result<(), crate::CliError> {
    let serial = crate::resolve_android_serial(device)?;
    let control = smix_sdk::android_device::AndroidDeviceControl::new();
    let s = serial.clone();
    let (after, verified) = crate::with_device_lease(&control, &serial, |leased| async move {
        Ok((kept_awake(&s, state).await?, leased))
    })
    .await?;
    let worded = on_off(state);
    if matches!(verified, Verified::Yes(_)) {
        println!(
            "stay-awake: {serial} {worded} \
             (a device setting — it outlives this run until set back)"
        );
    } else {
        println!("stay-awake: {serial} was asked for {worded}");
    }
    let result = changes::SIM_STAY_AWAKE.done(
        Some(Device {
            id: serial,
            kind: crate::device_kind_of(device),
        }),
        verified,
    );
    match after {
        Some(after) => result.after(&after),
        None => result,
    }
    .print();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simulator_is_locked_only_when_its_lock_state_read_so() {
        let said = |locked| {
            let device = Device {
                id: "U".into(),
                kind: DeviceKind::Simulator,
            };
            serde_json::to_value(simulator_locked(device, locked)).expect("a result serializes")
        };
        for read in [Locked::Already, Locked::Read] {
            let got = said(read);
            assert_eq!(got["verified"], true, "{got}");
            assert_eq!(got["after"], serde_json::json!({ "locked": true }));
        }
        let got = said(Locked::NotRead(
            "U reads as not locked 5 s after its lock button".into(),
        ));
        assert_eq!(got["ok"], true, "{got}");
        assert_eq!(got["verified"], false, "{got}");
        assert_eq!(
            got["why"],
            "U reads as not locked 5 s after its lock button"
        );
        assert!(got["after"].is_null(), "{got}");
    }

    #[test]
    fn the_setting_read_after_the_write_decides() {
        let (after, verified) = stay_awake_read(true, Ok("7\n".into()));
        assert_eq!(after, Some(StayAwake { stay_awake: true }));
        assert_eq!(verified, Verified::read_in_a_test());
        let (after, verified) = stay_awake_read(true, Ok("0\n".into()));
        assert_eq!(after, Some(StayAwake { stay_awake: false }));
        assert_eq!(
            verified,
            Verified::No("asked for stay-awake on and stay_on_while_plugged_in reads 0".into())
        );
        let (after, verified) = stay_awake_read(false, Ok("null\n".into()));
        assert_eq!(after, None);
        assert_eq!(
            verified,
            Verified::No("asked for stay-awake off and stay_on_while_plugged_in reads null".into())
        );
        let (after, verified) = stay_awake_read(false, Err("device offline".into()));
        assert_eq!(after, None);
        assert_eq!(
            verified,
            Verified::No(
                "stay_on_while_plugged_in could not be read after being set off: device offline"
                    .into()
            )
        );
    }
}
