//! When `smix sim boot` says a device is booted.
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
use smix_error::Cause;
use std::process::ExitCode;

/// How long an emulator found running and not yet booted is given: what
/// one smix starts itself is given.
const FOUND_BOOTING: std::time::Duration = std::time::Duration::from_secs(180);

/// The boot id of an emulator found running, read before smix makes any
/// call of its own on it. One that has not finished booting (another
/// session started it a moment ago) is waited for like one smix started:
/// an unlock or a settings write on a system still coming up is lost.
pub(crate) async fn boot_id_now(serial: &str) -> Result<String, String> {
    let adb = smix_adb::AdbClient::new();
    match adb.boot_reading(serial).await {
        Ok(smix_adb::BootReading::Answer {
            booted: true,
            boot_id,
        }) => Ok(boot_id),
        Ok(smix_adb::BootReading::Answer { booted: false, .. }) => {
            adb.wait_for_boot(serial, FOUND_BOOTING).await.map_err(|e| {
                format!(
                    "{serial} is listed by adb and had not finished booting {}s later: {e}",
                    FOUND_BOOTING.as_secs()
                )
            })
        }
        Ok(smix_adb::BootReading::NoAnswer) => Err(format!(
            "{serial} is listed by adb and gave no boot id when asked"
        )),
        Err(e) => Err(format!(
            "{serial} is listed by adb and did not answer when asked for its boot id: {e}"
        )),
    }
}

/// Why a device that came up is not reported as booted: one of smix's own
/// calls on it failed. The device was not stopped, and the sentence says so.
fn own_call_failed(id: &str, what: &str, e: &dyn std::fmt::Display) -> String {
    format!(
        "{id} is not reported as booted because {what}: {e}. It is still running, and what \
         the device ledger says about who started it is unchanged"
    )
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
    if let Err(e) = crate::boot_unlock::leave_unlocked(serial, unlock_pin).await {
        let why = own_call_failed(serial, "its lock screen is still in the way", &e);
        return Err(not_said(acted_on, why));
    }
    if let Err(e) = crate::settings_cmd::defaults::apply_at_boot(simctl, device, serial).await {
        return Err(not_said(acted_on, own_call_failed(serial, SETTINGS, &e)));
    }
    let read = smix_adb::AdbClient::new().boot_reading(serial).await;
    let held = match &read {
        Ok(reading) => smix_adb::same_boot(&seen, reading).map(|()| reading),
        Err(e) => Err(format!("it did not answer: {e}")),
    };
    match held {
        Ok(reading) => {
            println!("booted: {serial}");
            changes::SIM_BOOT
                .done(acted_on, Verified::read_as_asked(reading))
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

const SETTINGS: &str = "its settings were not read, or did not take this machine's defaults";

/// Do what smix does to a simulator once it is up, then say `booted:` with
/// what the device list says of it.
pub(crate) async fn finish_simulator(
    simctl: &smix_simctl::SimctlClient,
    device: &str,
    udid: &str,
) -> Result<ExitCode, CliError> {
    let acted_on = crate::sim_read_back::device(device, udid);
    if let Err(e) = crate::boot_record::enforce_registered_locale(simctl, device, udid).await {
        let why = own_call_failed(udid, "its registered locale was not put in place", &e);
        return Err(not_said(acted_on, why));
    }
    if let Err(e) = crate::settings_cmd::defaults::apply_at_boot(simctl, device, udid).await {
        return Err(not_said(acted_on, own_call_failed(udid, SETTINGS, &e)));
    }
    let verified = crate::sim_read_back::simulator_booted(simctl, udid).await;
    println!("booted: {udid}");
    changes::SIM_BOOT.done(acted_on, verified).print();
    Ok(ExitCode::SUCCESS)
}

/// The boot is not said: the result carries why, and the command fails
/// with the same sentence.
fn not_said(device: Option<Device>, why: String) -> CliError {
    changes::SIM_BOOT
        .done(device, Verified::No(why.clone()))
        .failed(Cause::Unknown, why.clone())
        .noted()
        .print();
    CliError::Other(why)
}
