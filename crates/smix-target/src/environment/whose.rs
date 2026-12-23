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
    let Some(recorded) = recorded_avd(serial, leases)? else {
        return Ok(None);
    };
    Ok(avd_there(serial)?
        .filter(|there| *there != recorded)
        .map(|there| (recorded, there)))
}

fn recorded_avd(serial: &str, leases: &LeaseDir) -> Result<Option<String>, String> {
    let lease = store::read(leases, serial)
        .map_err(|e| format!("the ledger of {serial} could not be read ({e})"))?;
    Ok(lease.as_ref().and_then(|lease| {
        lease.known_resources().find_map(|row| match row {
            Resource::Emulator { avd, .. } => Some(avd.clone()),
            _ => None,
        })
    }))
}

fn avd_there(serial: &str) -> Result<Option<String>, String> {
    told_by(smix_adb::process_on(serial), || {
        let port = serial
            .strip_prefix("emulator-")
            .and_then(|p| p.parse().ok());
        let port = port.ok_or_else(|| format!("{serial} names no port"))?;
        smix_adb::server::console_avd_name(port).map_err(|e| e.to_string())
    })
}

/// The process table does not tell two apart that were started without a port;
/// their consoles do.
fn told_by(
    table: Result<Option<smix_adb::EmulatorProcess>, String>,
    console: impl FnOnce() -> Result<String, String>,
) -> Result<Option<String>, String> {
    match table {
        Ok(process) => Ok(process.map(|process| process.avd)),
        Err(why) => match console() {
            Ok(avd) => Ok(Some(avd)),
            Err(e) => Err(format!("{why}; its console: {e}")),
        },
    }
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
/// one's settings were, when it had any, or that a ledger without an AVD got
/// none because it was not read.
///
/// # Errors
///
/// Which AVD is there could not be told, or the ledger not be written.
pub fn name_the_one_there(serial: &str, leases: &LeaseDir) -> Result<Option<String>, String> {
    let row = |avd: String| Resource::Emulator {
        avd,
        console_log: None,
        proc: None,
    };
    if serial.starts_with("emulator-") && recorded_avd(serial, leases)?.is_none() {
        return match avd_there(serial) {
            Ok(None) => Ok(None),
            Ok(Some(avd)) => store::add_resource(leases, serial, row(avd))
                .map(|()| None)
                .map_err(|e| e.to_string()),
            Err(why) => Ok(Some(format!(
                "which AVD this is was not read, so the ledger does not say whose settings it \
                 keeps: {why}"
            ))),
        };
    }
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
    store::add_resource(leases, serial, row(there.clone())).map_err(|e| e.to_string())?;
    Ok((!changes.is_empty()).then(|| not_put_on(&quit, &there, &changes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_is_asked_only_when_the_table_does_not_tell() {
        let phone = || smix_adb::EmulatorProcess {
            pid: 7,
            avd: "phone".into(),
            port: None,
        };
        let not_asked = || -> Result<String, String> { panic!("the table told") };
        assert_eq!(told_by(Ok(None), not_asked), Ok(None));
        assert_eq!(
            told_by(Ok(Some(phone())), not_asked),
            Ok(Some("phone".into()))
        );
        let two = || Err("two without a port".to_string());
        assert_eq!(
            told_by(two(), || Ok("tablet".into())),
            Ok(Some("tablet".into()))
        );
        let neither = told_by(two(), || Err("silent".into())).expect_err("nobody told");
        assert!(
            neither.contains("two without a port") && neither.contains("silent"),
            "{neither}"
        );
    }
}
