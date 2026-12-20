//! The screen: `smix sim lock` turns it off, which locks it when the device
//! has a lock screen; `wake` and `stay-awake` turn it on and keep it on.

use crate::outcome::looked::{self, AtDeadline};
use crate::outcome::{Device, Fields, Verified, changes, read_once::ReadOnceAt};
use serde_json::json;
use smix_adb::{AdbClient, AdbError, Wakefulness};
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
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
    crate::CliError::adb(e)
}

/// Turning the screen off ends what anyone is doing on the device, so it
/// goes through the device's lease, as `wake` and `stay-awake` do.
pub async fn run(simctl: &SimctlClient, args: LockArgs) -> Result<(), crate::CliError> {
    let kind = crate::device_kind_of(&args.device);
    if kind == DeviceKind::Simulator {
        let udid = crate::resolve_device(&args.device)?;
        let lock = async { simctl.lock(&udid).await.map_err(crate::CliError::lock) };
        let locked = crate::device_for::holding(kind, &udid, lock).await?;
        match &locked {
            Locked::Already => println!("lock: {udid} already locked"),
            Locked::Read => println!("lock: {udid} locked"),
            Locked::ReadUnlocked(_) | Locked::NotRead(_) => {
                println!("lock: {udid} was sent the lock button")
            }
        }
        simulator_locked(Device { id: udid, kind }, locked).print();
        return Ok(());
    }
    let serial = crate::resolve_android_serial(&args.device)?;
    let read = crate::device_for::holding(kind, &serial, sleep(&serial)).await?;
    screen_off(Device { id: serial, kind }, read).print();
    Ok(())
}

/// What an Android screen told to sleep came to: off, and whether locked,
/// or why neither was read.
fn screen_off(device: Device, read: Result<bool, Unverified>) -> crate::outcome::result::Outcome {
    match read {
        Ok(locked) => changes::SIM_LOCK
            .done(Some(device), Verified::read_as_asked(&locked))
            .after(&Screen {
                screen: "off",
                locked: Some(locked),
            })
            .read_at(Some(ReadOnceAt::WakeLock)),
        Err(not) => changes::SIM_LOCK.done(Some(device), not.into()),
    }
}

/// What a simulator's lock came to: both locked answers are a read of
/// SpringBoard's lock state, before the button or within 5 s of it.
fn simulator_locked(device: Device, locked: Locked) -> crate::outcome::result::Outcome {
    match locked {
        Locked::Already | Locked::Read => changes::SIM_LOCK
            .done(Some(device), Verified::read_as_asked(&locked))
            .after(&crate::outcome::fields!({ "locked": true }))
            .read_at(Some(ReadOnceAt::WakeLock)),
        Locked::ReadUnlocked(why) => {
            changes::SIM_LOCK.done(Some(device), read_unlocked(why).into())
        }
        Locked::NotRead(why) => changes::SIM_LOCK.done(Some(device), Verified::unread(why)),
    }
}

fn read_unlocked(why: String) -> Unverified {
    Unverified::differs(Cause::Device, ReadValue::flag(false), why)
}

#[derive(Debug, PartialEq, Eq)]
enum StillUp {
    Reads(&'static str, ReadValue),
    Unreported(&'static str),
}

fn not_asleep(wakefulness: Option<Wakefulness>) -> Option<StillUp> {
    match wakefulness {
        Some(Wakefulness::Asleep | Wakefulness::Dozing) => None,
        Some(Wakefulness::Awake) => Some(StillUp::Reads(
            "the screen is still on",
            ReadValue::of(json!({"screen": "on"})),
        )),
        None => Some(StillUp::Unreported(
            "Android did not report a recognized wakefulness state",
        )),
    }
}

fn keyguard_said(showing: Option<bool>) -> Result<bool, StillUp> {
    match showing {
        Some(true) => Ok(true),
        Some(false) => Err(StillUp::Reads(
            "the keyguard is still hidden",
            ReadValue::of(json!({"screen": "off", "locked": false})),
        )),
        None => Err(StillUp::Unreported(
            "Android did not report whether the keyguard is showing",
        )),
    }
}

impl StillUp {
    fn reason(&self) -> &'static str {
        match self {
            Self::Reads(reason, _) | Self::Unreported(reason) => reason,
        }
    }
}

/// What stood in the way at the last look and at the one before it. A state
/// Android did not report is no read of one.
fn still_up_said(up: &StillUp, previous: Option<&StillUp>) -> Unverified {
    const AFTER: &str = "5 s after being put to sleep";
    let reason = up.reason();
    let read = |up: &StillUp| match up {
        StillUp::Reads(_, read) => Some(read.clone()),
        StillUp::Unreported(_) => None,
    };
    let Some(last) = read(up) else {
        return Unverified::unread(format!("{reason} {AFTER}"));
    };
    let before = previous.and_then(|older| Some((older.reason(), read(older)?)));
    Unverified::at_the_deadline(
        (&(reason, last), before.as_ref()),
        Cause::Device,
        |(_, read)| read.clone(),
        |at| match at {
            AtDeadline::Same | AtDeadline::OneLook => format!("{reason} {AFTER}"),
            AtDeadline::Changed((older, _)) => {
                format!("{} {AFTER}", looked::at_two_looks(older, reason))
            }
        },
        |a, b| a == b,
    )
}

/// One look at a screen that was told to sleep: off, and whether locked,
/// or what still stands in the way.
async fn asleep(adb: &AdbClient, serial: &str) -> Result<Result<bool, StillUp>, AdbError> {
    if let Some(up) = not_asleep(adb.wakefulness(serial).await?) {
        return Ok(Err(up));
    }
    if adb.lock_screen_disabled(serial).await? {
        return Ok(Ok(false));
    }
    Ok(keyguard_said(adb.keyguard_showing(serial).await?))
}

async fn sleep(serial: &str) -> Result<Result<bool, Unverified>, crate::CliError> {
    let adb = AdbClient::new();
    adb.sleep_screen(serial).await.map_err(failed)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut previous = None;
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
                return Ok(Ok(locked));
            }
            Ok(Err(reason)) => reason,
            Err(e) => {
                break Unverified::unread(format!(
                    "the screen could not be read after being put to sleep: {e}"
                ));
            }
        };
        if looked >= deadline {
            break still_up_said(&reason, previous.as_ref());
        }
        previous = Some(reason);
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    println!("lock: {serial} was told to sleep");
    Ok(Err(why))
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
    let mut previous = None;
    loop {
        let looked = Instant::now();
        let read = adb.wakefulness(serial).await.map_err(|e| e.to_string());
        let settled = matches!(read, Ok(Some(Wakefulness::Awake)) | Err(_));
        if settled || looked >= deadline {
            return Ok(wake_read(read, previous));
        }
        previous = read.ok().flatten();
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// What the last read of the power manager after the wake key is worth,
/// beside the wakefulness the look before it read.
fn wake_read(last: Result<Option<Wakefulness>, String>, previous: Option<Wakefulness>) -> Verified {
    let said = |state: &str| {
        format!(
            "the screen did not come on within {WAKES_WITHIN:?}: dumpsys power last said {state}"
        )
    };
    match last {
        Ok(Some(read @ Wakefulness::Awake)) => Verified::read_as_asked(&read),
        Ok(Some(w)) => Unverified::at_the_deadline(
            (&w, previous.as_ref()),
            Cause::Device,
            |w| ReadValue::word(wakefulness_word(*w)),
            |at| {
                let now = format!("mWakefulness={w:?}");
                said(&match at {
                    AtDeadline::Same | AtDeadline::OneLook => now,
                    AtDeadline::Changed(older) => {
                        looked::at_two_looks(format_args!("mWakefulness={older:?}"), now)
                    }
                })
            },
            |a, b| a == b,
        )
        .into(),
        Ok(None) => Verified::unread(said("nothing it could read")),
        Err(e) => Verified::unread(format!(
            "the screen could not be read after the wake key: {e}"
        )),
    }
}

fn wakefulness_word(w: Wakefulness) -> &'static str {
    match w {
        Wakefulness::Asleep => "Asleep",
        Wakefulness::Dozing => "Dozing",
        Wakefulness::Awake => "Awake",
    }
}

/// The result of the wake key: the screen as on only when it read so.
fn woke(device: Device, verified: Verified) -> crate::outcome::result::Outcome {
    let on = matches!(verified, Verified::Matched(_));
    let result = changes::SIM_WAKE.done(Some(device), verified);
    if on {
        result
            .after(&Screen {
                screen: "on",
                locked: None,
            })
            .read_at(Some(ReadOnceAt::WakeLock))
    } else {
        result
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
    let on = matches!(verified, Verified::Matched(_));
    if on {
        println!(
            "wake: {serial} screen is on \
             (a passcode lock is untouched — this lights the screen, it does not unlock)"
        );
    } else {
        println!("wake: {serial} was sent the wake key");
    }
    let device = Device {
        id: serial,
        kind: crate::device_kind_of(device),
    };
    woke(device, verified).print();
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
                Verified::unread(format!(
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
    let why = format!(
        "asked for stay-awake {} and stay_on_while_plugged_in reads {said}",
        on_off(asked)
    );
    let verified = match read {
        Some(other) => Verified::differs(
            Cause::Device,
            ReadValue::of(json!({"stayAwake": other})),
            why,
        ),
        None => Verified::unread(why),
    };
    (after, verified)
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
    if matches!(verified, Verified::Matched(_)) {
        println!(
            "stay-awake: {serial} {worded} \
             (a device setting — it outlives this run until set back)"
        );
    } else {
        println!("stay-awake: {serial} was asked for {worded}");
    }
    let device = Device {
        id: serial,
        kind: crate::device_kind_of(device),
    };
    kept(device, after, verified).print();
    Ok(())
}

/// The result of writing stay-awake, with the setting when it was read.
fn kept(
    device: Device,
    after: Option<StayAwake>,
    verified: Verified,
) -> crate::outcome::result::Outcome {
    let result = changes::SIM_STAY_AWAKE.done(Some(device), verified);
    match after {
        Some(after) => result.after(&after),
        None => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::held::{devices, held};
    use smix_runner_wire::ReadOutcome;

    /// Every device kind with every answer a lock can come to: a
    /// simulator's four, and an Android screen off and locked, off with
    /// no lock screen, or not read.
    #[test]
    fn every_lock_ends_in_a_result_whatever_was_read() {
        let simulator = || {
            [
                Locked::Already,
                Locked::Read,
                Locked::ReadUnlocked("reads as not locked 5 s after its lock button".into()),
                Locked::NotRead("the lock state could not be read".into()),
            ]
        };
        let android = || {
            [
                Ok(true),
                Ok(false),
                Err(Unverified::unread("the screen could not be read")),
            ]
        };
        let (mut built, mut as_asked) = (0, 0);
        for device in devices() {
            for locked in simulator() {
                let yes = match &locked {
                    Locked::Already | Locked::Read => true,
                    Locked::ReadUnlocked(_) | Locked::NotRead(_) => false,
                };
                let at = format!("{device:?} {locked:?}");
                let device = device.clone();
                held("sim lock", yes, &at, || simulator_locked(device, locked));
                built += 1;
                as_asked += usize::from(yes);
            }
            for read in android() {
                let yes = read.is_ok();
                let at = format!("{device:?} {read:?}");
                let device = device.clone();
                held("sim lock", yes, &at, || screen_off(device, read));
                built += 1;
                as_asked += usize::from(yes);
            }
        }
        assert_eq!(built, 4 * (4 + 3));
        assert_eq!(as_asked, 4 * (2 + 2));
    }

    /// The wake key followed by each state the power manager names, by a
    /// dump it could not read, and by a read that failed.
    #[test]
    fn every_wake_ends_in_a_result_whatever_the_power_manager_said() {
        let reads = || {
            [
                Ok(Some(Wakefulness::Awake)),
                Ok(Some(Wakefulness::Asleep)),
                Ok(Some(Wakefulness::Dozing)),
                Ok(None),
                Err("device offline".to_string()),
            ]
        };
        let (mut built, mut as_asked) = (0, 0);
        for device in devices() {
            for read in reads() {
                let yes = match &read {
                    Ok(Some(Wakefulness::Awake)) => true,
                    Ok(Some(Wakefulness::Asleep | Wakefulness::Dozing) | None) | Err(_) => false,
                };
                let at = format!("{device:?} {read:?}");
                let device = device.clone();
                held("sim wake", yes, &at, || {
                    woke(device, wake_read(read, Some(Wakefulness::Asleep)))
                });
                built += 1;
                as_asked += usize::from(yes);
            }
        }
        assert_eq!(built, 4 * 5);
        assert_eq!(as_asked, 4);
    }

    /// On or off, with the setting read as a mask, as zero, as `null`, as
    /// nothing, as words, or not read at all.
    #[test]
    fn every_stay_awake_ends_in_a_result_whatever_the_setting_read() {
        let reads = || {
            ["7", "0", "null", "", "not a number"]
                .map(|raw| Ok(format!("{raw}\n")))
                .into_iter()
                .chain([Err("device offline".to_string())])
        };
        let (mut built, mut as_asked) = (0, 0);
        for device in devices() {
            for asked in [true, false] {
                for read in reads() {
                    let yes = read == Ok(if asked { "7\n" } else { "0\n" }.to_string());
                    let at = format!("{device:?} asked={asked} {read:?}");
                    let device = device.clone();
                    held("sim stay-awake", yes, &at, || {
                        let (after, verified) = stay_awake_read(asked, read);
                        kept(device, after, verified)
                    });
                    built += 1;
                    as_asked += usize::from(yes);
                }
            }
        }
        assert_eq!(built, 4 * 2 * 6);
        assert_eq!(as_asked, 4 * 2);
    }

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
        let got = said(Locked::ReadUnlocked(
            "U reads as not locked 5 s after its lock button".into(),
        ));
        assert_eq!(got["ok"], false, "{got}");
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
            Verified::differs(
                Cause::Device,
                ReadValue::of(json!({"stayAwake": false})),
                "asked for stay-awake on and stay_on_while_plugged_in reads 0"
            )
        );
        let (after, verified) = stay_awake_read(false, Ok("null\n".into()));
        assert_eq!(after, None);
        assert_eq!(
            verified,
            Verified::unread("asked for stay-awake off and stay_on_while_plugged_in reads null")
        );
        let (after, verified) = stay_awake_read(false, Err("device offline".into()));
        assert_eq!(after, None);
        assert_eq!(
            verified,
            Verified::unread(
                "stay_on_while_plugged_in could not be read after being set off: device offline"
            )
        );
    }

    #[test]
    fn sleep_reads_distinguish_the_screen_and_keyguard_from_missing_answers() {
        use StillUp::{Reads, Unreported};
        let screen_on = ReadValue::of(json!({"screen": "on"}));
        let hidden = ReadValue::of(json!({"screen": "off", "locked": false}));
        for (wakefulness, expected) in [
            (
                Some(Wakefulness::Awake),
                Some(Reads("the screen is still on", screen_on.clone())),
            ),
            (
                None,
                Some(Unreported(
                    "Android did not report a recognized wakefulness state",
                )),
            ),
            (Some(Wakefulness::Asleep), None),
            (Some(Wakefulness::Dozing), None),
        ] {
            assert_eq!(not_asleep(wakefulness), expected);
        }
        for (showing, expected) in [
            (Some(true), Ok(true)),
            (
                Some(false),
                Err(Reads("the keyguard is still hidden", hidden)),
            ),
            (
                None,
                Err(Unreported(
                    "Android did not report whether the keyguard is showing",
                )),
            ),
        ] {
            assert_eq!(keyguard_said(showing), expected);
        }
        let still_on = Reads("the screen is still on", screen_on.clone());
        let not = still_up_said(&still_on, Some(&still_on));
        assert_eq!(not.read_outcome(), ReadOutcome::Differs);
        assert_eq!(not.whose(), Some(Cause::Device));
        assert_eq!(not.read(), Some(&screen_on));
        assert_eq!(
            not.why(),
            "the screen is still on 5 s after being put to sleep"
        );
        let unreported = Unreported("Android did not report a recognized wakefulness state");
        let not = still_up_said(&unreported, Some(&still_on));
        assert_eq!(not.read_outcome(), ReadOutcome::Unread);
        assert_eq!(not.read(), None);
        assert_eq!(
            not.why(),
            "Android did not report a recognized wakefulness state 5 s after being put to sleep"
        );
    }

    #[test]
    fn wake_reads_distinguish_off_states_from_missing_answers() {
        for (read, expected) in [
            (Ok(Some(Wakefulness::Asleep)), ReadOutcome::Differs),
            (Ok(Some(Wakefulness::Dozing)), ReadOutcome::Differs),
            (Ok(None), ReadOutcome::Unread),
            (Err("device offline".into()), ReadOutcome::Unread),
        ] {
            let previous = read.clone().ok().flatten();
            assert_eq!(wake_read(read, previous).read_outcome(), expected);
        }
    }

    #[test]
    fn screen_mismatches_keep_the_observed_values() {
        let twice = |up: StillUp| still_up_said(&up, Some(&up));
        let woken = |w| wake_read(Ok(Some(w)), Some(w)).split().unwrap_err();
        let cases = [
            (read_unlocked("w".into()), ReadValue::flag(false)),
            (
                twice(keyguard_said(Some(false)).unwrap_err()),
                ReadValue::of(json!({"screen": "off", "locked": false})),
            ),
            (
                twice(not_asleep(Some(Wakefulness::Awake)).expect("still up")),
                ReadValue::of(json!({"screen": "on"})),
            ),
            (woken(Wakefulness::Asleep), ReadValue::word("Asleep")),
            (woken(Wakefulness::Dozing), ReadValue::word("Dozing")),
            (
                stay_awake_read(true, Ok("0".into())).1.split().unwrap_err(),
                ReadValue::of(json!({"stayAwake": false})),
            ),
        ];
        let mut checked = 0;
        for (not, read) in cases {
            assert_eq!(not.read(), Some(&read), "{not:?}");
            checked += 1;
        }
        assert_eq!(checked, 6);
    }

    #[test]
    fn a_screen_read_two_ways_at_the_last_two_looks_is_still_changing() {
        let on = not_asleep(Some(Wakefulness::Awake)).expect("still up");
        let hidden = keyguard_said(Some(false)).unwrap_err();
        let silent = keyguard_said(None).unwrap_err();
        let not = still_up_said(&hidden, Some(&on));
        assert_eq!(
            not.last_reads(),
            Some(&[
                ReadValue::of(json!({"screen": "on"})),
                ReadValue::of(json!({"screen": "off", "locked": false})),
            ])
        );
        assert_eq!(
            not.why(),
            "the screen is still on at one look and the keyguard is still hidden at the next 5 s \
             after being put to sleep"
        );
        for previous in [None, Some(&silent)] {
            let once = still_up_said(&hidden, previous);
            assert_eq!((once.whose(), once.last_reads()), (None, None), "{once:?}");
        }

        let dozing = Ok(Some(Wakefulness::Dozing));
        let not = wake_read(dozing.clone(), Some(Wakefulness::Asleep))
            .split()
            .unwrap_err();
        assert_eq!(
            not.last_reads(),
            Some(&["Asleep", "Dozing"].map(ReadValue::word))
        );
        assert!(
            not.why()
                .contains("mWakefulness=Asleep at one look and mWakefulness=Dozing at the next"),
            "{not:?}"
        );
        let once = wake_read(dozing, None).split().unwrap_err();
        assert_eq!((once.whose(), once.last_reads()), (None, None), "{once:?}");
    }

    #[test]
    fn a_simulator_read_unlocked_fails_the_lock() {
        let not = read_unlocked("the simulator reads unlocked".into());
        crate::outcome::held::result_fails_on_what_it_read(
            changes::SIM_LOCK.done(None, not.into()),
            "sim lock",
        );
    }
}
