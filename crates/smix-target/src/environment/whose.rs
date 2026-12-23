//! Whose settings a ledger keeps: an emulator's serial is its port, and
//! another AVD can have it by the time they are put back.

use smix_lease::Resource;
use smix_lease::environment::{EnvChange, recorded, were};
use smix_lease::store::{self, LeaseDir};

/// The AVD the ledger in `leases` records for `serial` and the other one that
/// runs on its port now; `None` when no other is seen there. An AVD that was
/// started again is the same one: what a run changed is on its disk.
///
/// # Errors
///
/// The ledger or the process table could not be read; the sentence.
pub fn another_avd(serial: &str, leases: &LeaseDir) -> Result<Option<(String, String)>, String> {
    let lease = smix_lease::store::read(leases, serial)
        .map_err(|e| format!("the ledger of {serial} could not be read ({e})"))?;
    let recorded = lease.as_ref().and_then(|lease| {
        lease.known_resources().find_map(|row| match row {
            Resource::Emulator { avd, .. } => Some(avd.clone()),
            _ => None,
        })
    });
    let Some(recorded) = recorded else {
        return Ok(None);
    };
    let there = match smix_adb::process_on(serial) {
        Ok(process) => process.map(|process| process.avd),
        // two started without a port are not told apart by the table
        Err(why) => Some(on_the_console(serial).map_err(|e| format!("{why}; its console: {e}"))?),
    };
    Ok(there
        .filter(|there| *there != recorded)
        .map(|there| (recorded, there)))
}

fn on_the_console(serial: &str) -> Result<String, String> {
    let port = serial
        .strip_prefix("emulator-")
        .and_then(|p| p.parse().ok());
    let port = port.ok_or_else(|| format!("{serial} names no port"))?;
    smix_adb::server::console_avd_name(port).map_err(|e| e.to_string())
}

/// What is said of settings that were changed on the AVD `quit` and are not
/// put on `there`, which has its port now.
#[must_use]
pub fn not_put_on(quit: &str, there: &str, changes: &[EnvChange]) -> String {
    format!(
        "the settings a run changed are recorded for the emulator of AVD `{quit}`, which has \
         quit; the one of `{there}` has its port now and is left as it is. Before that run: {}",
        were(changes)
    )
}

/// Have the ledger name the AVD on `serial` before a setting of it is written
/// there. What it kept of the one that quit goes; the sentence says what that
/// one's settings were, when it had any.
///
/// # Errors
///
/// Which AVD is there could not be told, or the ledger not be written.
pub fn name_the_one_there(serial: &str, leases: &LeaseDir) -> Result<Option<String>, String> {
    let Some((quit, there)) = another_avd(serial, leases)? else {
        return Ok(None);
    };
    let changes = recorded(leases, serial).map_err(|e| e.to_string())?;
    let kept = |r: &Resource| match r {
        // of the runner in use now
        Resource::ReversePort { .. } => true,
        Resource::Environment { .. } => false,
        r => !smix_lease::ends_with_the_boot(r),
    };
    store::retain_resources(leases, serial, kept).map_err(|e| e.to_string())?;
    let row = Resource::Emulator {
        avd: there.clone(),
        console_log: None,
        proc: None,
    };
    store::add_resource(leases, serial, row).map_err(|e| e.to_string())?;
    Ok((!changes.is_empty()).then(|| not_put_on(&quit, &there, &changes)))
}
