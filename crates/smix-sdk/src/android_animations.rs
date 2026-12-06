//! Android's animation scales: zeroed for a run, put back after it.
//!
//! The scales are global settings of the device, and they outlive the
//! run that wrote them. A consumer's app reads `animator_duration_scale
//! == 0` as the user's reduce-motion preference, so after one `smix
//! run` their emulator's app stayed in reduced motion until somebody
//! opened developer options. Putting `1` back is not putting back: a
//! fresh emulator has no `animator_duration_scale` key at all, and
//! `settings get` prints `null` for it. What is put back is what was
//! read, key by key — a value verbatim, an absent key deleted.
//!
//! Which values those were is kept on the machine, not in this
//! process: a run killed by SIGKILL never reaches its restore, and the
//! next run on that device would otherwise read the zeros it left as
//! the device's own. See `smix_lease::held`.

use smix_adb::AdbClient;
use smix_lease::ProcIdentity;
use smix_lease::held::{self, HeldDir, Settings};
use smix_lease::store::identify_self;
use smix_simctl::DeviceControlError;

pub use smix_adb::settings::ANIMATION_SCALES as ANDROID_ANIMATION_SCALES;

/// Whether an Android scale reads as off, however the device spells
/// zero (`0`, `0.0`).
fn scale_is_off(value: &str) -> bool {
    value.trim().parse::<f64>().is_ok_and(|n| n == 0.0)
}

/// Judge what a device gave back after being told to stop animating.
///
/// Takes `(setting, value-read-back)` pairs and returns the ones that
/// did not take. A device is not trusted to have honoured a write:
/// `simctl ui appearance` is documented per-simulator and behaves
/// globally, and this project has been bitten by exactly that shape
/// before. A switch that reports success while the device kept its
/// animations is worse than no switch, because the run that follows
/// looks deterministic and is not.
///
/// Two vocabularies, because two platforms: an Android scale is off at
/// `0`, however it is spelled (`0`, `0.0`); iOS Reduce Motion is on at
/// `1`. Anything else — including the empty string and `null` that
/// `settings get` prints for a key never written — is a failure that
/// names itself.
pub fn animation_settings_verified(read_back: &[(&str, &str)]) -> Result<(), Vec<String>> {
    let mut bad = Vec::new();
    for (setting, value) in read_back {
        let v = value.trim();
        let ok = if setting.starts_with("UIAccessibility") {
            v == "1"
        } else {
            scale_is_off(v)
        };
        if !ok {
            let seen = if v.is_empty() { "<empty>" } else { v };
            bad.push(format!(
                "{setting} read back as {seen}, so the device did not take it"
            ));
        }
    }
    if bad.is_empty() { Ok(()) } else { Err(bad) }
}

fn shell_err(e: smix_adb::AdbError, subcommand: &str) -> DeviceControlError {
    super::android_device::adb_to_simctl_err(e, subcommand)
}

fn held_dir() -> Result<HeldDir, DeviceControlError> {
    HeldDir::machine().ok_or_else(|| {
        DeviceControlError::non_zero_exit(
            "settings",
            -1,
            "this machine has nowhere to record the device's animation \
             settings before changing them: neither SMIX_MACHINE_DIR, \
             XDG_DATA_HOME nor HOME is set",
        )
    })
}

fn holder_alive(h: &ProcIdentity) -> Result<bool, String> {
    smix_lease::holder::probe_checked(h)
        .map(|p| p.identity_matches)
        .map_err(|e| e.0)
}

fn lease_err(e: impl std::fmt::Display) -> DeviceControlError {
    DeviceControlError::non_zero_exit("settings", -1, e.to_string())
}

async fn lock_device(serial: &str) -> Result<held::LockedDevice, DeviceControlError> {
    let dir = held_dir()?;
    let serial = serial.to_owned();
    tokio::task::spawn_blocking(move || dir.lock_device(&serial))
        .await
        .map_err(lease_err)?
        .map_err(lease_err)
}

/// Zero the scales for this process, recording what they were if this
/// process is the first holder. Read back and refused if they did not
/// take; a later holder of a device another run already quietened
/// registers and writes nothing.
pub(crate) async fn hold(client: &AdbClient, serial: &str) -> Result<(), DeviceControlError> {
    let lock = lock_device(serial).await?;
    let current = client
        .animation_scales(serial)
        .await
        .map_err(|e| shell_err(e, "shell settings get"))?;
    let me = identify_self();
    let joined = lock
        .join(me.clone(), &current, scale_is_off, holder_alive)
        .map_err(lease_err)?;
    if !joined.first {
        return Ok(());
    }
    if let Err(change) = quiet(client, serial).await {
        if let Err(rollback) = restore(
            client,
            serial,
            lock.leave(&me, holder_alive).map_err(lease_err)?,
        )
        .await
        {
            return Err(lease_err(format!(
                "{change}; restoring previous scales failed: {rollback}"
            )));
        }
        return Err(change);
    }
    Ok(())
}

async fn quiet(client: &AdbClient, serial: &str) -> Result<(), DeviceControlError> {
    let zero: Settings = ANDROID_ANIMATION_SCALES
        .into_iter()
        .map(|k| (k.to_string(), Some("0".into())))
        .collect();
    client
        .write_animation_scales(serial, &zero)
        .await
        .map_err(|e| shell_err(e, "shell settings"))?;
    let read_back = client
        .animation_scales(serial)
        .await
        .map_err(|e| shell_err(e, "shell settings get"))?;
    let pairs: Vec<(&str, &str)> = read_back
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_deref().unwrap_or("null")))
        .collect();
    animation_settings_verified(&pairs).map_err(|bad| {
        DeviceControlError::non_zero_exit(
            "shell settings get",
            1,
            format!(
                "animations were not quietened on {serial}: {}",
                bad.join("; ")
            ),
        )
    })
}

/// Leave the device's holders; when this process was the last one
/// alive, put the recorded scales back exactly — a value verbatim, an
/// absent key deleted — and only then let the record go. Nothing
/// recorded means nothing to put back.
pub(crate) async fn release(client: &AdbClient, serial: &str) -> Result<(), DeviceControlError> {
    let last = lock_device(serial)
        .await?
        .leave(&identify_self(), holder_alive)
        .map_err(lease_err)?;
    restore(client, serial, last).await
}

async fn restore(
    client: &AdbClient,
    serial: &str,
    last: Option<held::LastOut>,
) -> Result<(), DeviceControlError> {
    let Some(last) = last else {
        return Ok(());
    };
    let originals = last.originals();
    client
        .write_animation_scales(serial, originals)
        .await
        .map_err(|e| shell_err(e, "shell settings"))?;
    let actual = client
        .animation_scales(serial)
        .await
        .map_err(|e| shell_err(e, "shell settings get"))?;
    for (key, expected) in originals {
        if actual.get(key) != Some(expected) {
            return Err(DeviceControlError::non_zero_exit(
                "settings",
                1,
                format!(
                    "{key} on {serial} should be {expected:?} after restore, read {:?}",
                    actual.get(key)
                ),
            ));
        }
    }
    last.restored().map_err(lease_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_is_zero_however_spelled() {
        assert!(scale_is_off("0"));
        assert!(scale_is_off("0.0\n"));
        assert!(!scale_is_off("1"));
        assert!(!scale_is_off("null"));
        assert!(!scale_is_off(""));
    }
}
