//! When `smix sim boot` says an emulator is booted.
//!
//! An emulator restored from a snapshot can leave adb for a few seconds
//! after it has answered as booted for the whole wait. `booted:` used to
//! be printed straight after the wait, ahead of the adb calls smix makes
//! itself (the unlock, the settings read): a device that left in between
//! was announced by a command that then failed, or by one that exited 0 a
//! moment before the next command found no device. It is said last now,
//! after one more reading that has to come from the kernel the wait saw.

use crate::CliError;
use crate::outcome::{Device, Verified, changes, fields};
use std::process::ExitCode;

/// The boot id an emulator found running answers with, before smix makes
/// any call of its own on it.
pub(crate) async fn boot_id_now(serial: &str) -> Result<String, String> {
    match smix_adb::AdbClient::new().boot_reading(serial).await {
        Ok(smix_adb::BootReading::Answer { boot_id, .. }) => Ok(boot_id),
        Ok(smix_adb::BootReading::NoAnswer) => Err(format!(
            "{serial} is listed by adb and gave no boot id when asked"
        )),
        Err(e) => Err(format!(
            "{serial} is listed by adb and did not answer when asked for its boot id: {e}"
        )),
    }
}

/// Do what smix does to an emulator once it is up, then read it once more
/// and say `booted:` only if the kernel `seen` still answers as booted.
pub(crate) async fn finish_emulator(
    simctl: &smix_simctl::SimctlClient,
    device: &str,
    serial: &str,
    seen: Result<String, String>,
    unlock_pin: Option<&str>,
) -> Result<ExitCode, CliError> {
    let acted_on = crate::sim_read_back::device(device, serial);
    let seen = match seen {
        Ok(id) => id,
        Err(why) => return Err(not_said(acted_on, why)),
    };
    let own_calls = async {
        crate::boot_unlock::leave_unlocked(serial, unlock_pin)
            .await
            .map_err(CliError::Other)?;
        crate::settings_cmd::defaults::apply_at_boot(simctl, device, serial).await
    };
    if let Err(e) = own_calls.await {
        return Err(not_said(acted_on, e.to_string()));
    }
    let held = match smix_adb::AdbClient::new().boot_reading(serial).await {
        Ok(reading) => smix_adb::same_boot(&seen, &reading),
        Err(e) => Err(format!("it did not answer: {e}")),
    };
    match held {
        Ok(()) => {
            println!("booted: {serial}");
            changes::SIM_BOOT
                .done(acted_on, Verified::Yes)
                .after(&fields!({ "bootId": seen }))
                .print();
            Ok(ExitCode::SUCCESS)
        }
        Err(why) => Err(not_said(
            acted_on,
            format!(
                "{serial} answered as booted and, read once more after smix's own calls \
                 on it, {why}. It is not reported as booted; \
                 `smix sim boot --device {device}` reads it again"
            ),
        )),
    }
}

/// The boot is not said: the result carries why, and the command fails
/// with the same sentence.
fn not_said(device: Option<Device>, why: String) -> CliError {
    changes::SIM_BOOT
        .done(device, Verified::No(why.clone()))
        .failed(why.clone())
        .noted()
        .print();
    CliError::Other(why)
}
