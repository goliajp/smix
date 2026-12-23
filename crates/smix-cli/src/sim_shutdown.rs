//! `smix sim shutdown`: turn off a device this machine turned on.

use crate::CliError;
use crate::device_ownership::{ShutdownVerdict, ownership_of, shutdown_verdict};
use crate::outcome::Verified;
use smix_adb::EmulatorProcess;
use smix_capsule::emulator_process::{self, RETURN_WAIT, Settled};
use smix_lease::ProcIdentity;

/// A device that is off after `sim shutdown`.
pub(crate) struct Off {
    pub(crate) verified: Verified,
    /// The process ended, for an emulator adb did not list.
    pub(crate) ended: Option<u32>,
}

/// Shut `udid` down, if this machine's ledger says smix booted it.
///
/// A device already off is the state that was asked for, and is answered
/// as that before anything else is asked: the ownership refusal below
/// begins "is running", and said it of a simulator that was shut down.
pub(crate) async fn shutdown(
    simctl: &smix_simctl::SimctlClient,
    udid: &str,
    emulator: bool,
) -> Result<Off, CliError> {
    let udid = udid.to_string();
    if let off @ Ok(false) = is_running(simctl, &udid, emulator).await {
        // adb not listing an emulator is not the emulator being off
        let left = if emulator {
            settled(&udid)?
        } else {
            Settled::Gone
        };
        match left {
            Settled::Gone => {
                forget_the_boot(&udid);
                println!("shutdown: {udid} was already shut down; nothing to do");
                let verified = Verified::read_as_asked(&off);
                return Ok(Off {
                    verified,
                    ended: None,
                });
            }
            Settled::Runs(process) => return ended(&udid, &process).await,
            Settled::Listed => {}
        }
    }
    // The boot row records who may shut a device down. It was once never
    // read: the shutdown went ahead and then cleared the row, and a device
    // somebody else booted was stopped by whoever tidied up next.
    match shutdown_verdict(ownership_of(&udid), &udid) {
        ShutdownVerdict::Proceed => {}
        ShutdownVerdict::Refuse { message } => {
            // this machine's ledger does not say the device is smix's to stop
            return Err(CliError::host(message));
        }
    }
    // Gone off since the look above is still the state asked for. The
    // mechanism differs by platform and the rule above does not: `emu kill` and `simctl shutdown` stop a
    // device in different ways, and both are only reached
    // once the ledger has said this process may.
    if emulator {
        if let Some(process) = stop_listed(&udid).await? {
            return ended(&udid, &process).await;
        }
    } else {
        match simctl.shutdown(&udid).await {
            Ok(()) => {}
            Err(smix_simctl::DeviceControlError::NonZeroExit { ref stderr, .. })
                if stderr.contains("current state: Shutdown") => {}
            Err(e) => return Err(e.into()),
        }
    }
    forget_the_boot(&udid);
    end_the_keeper(&udid);
    println!("shutdown: {udid}");
    let verified = read_off(is_running(simctl, &udid, emulator).await, &udid, emulator);
    Ok(Off {
        verified,
        ended: None,
    })
}

/// Whether the emulator adb lists on `serial` may be told to quit, asked
/// right before it is: after a wait another session can hold it, and an
/// emulator nobody recorded can have taken the port.
pub(crate) fn may_stop(serial: &str, leases: &smix_lease::store::LeaseDir) -> Result<(), CliError> {
    emulator_process::holder_allows(serial, leases, "the shutdown").map_err(CliError::host)?;
    emulator_process::may_be_the_recorded(serial, leases).map_err(|why| {
        let way_on = match why {
            emulator_process::NotOurs::Another(_) => format!(
                ". `smix lease clear --device {serial}` takes away the record of the one that quit"
            ),
            emulator_process::NotOurs::Unread(_) => String::new(),
        };
        CliError::host(format!("{serial} was not shut down: {why}{way_on}"))
    })
}

/// Tell the emulator adb lists on `serial` to quit, when it can be the one
/// smix started. What is left of it once
/// adb has stopped listing it: its process, when that did not go.
async fn stop_listed(serial: &str) -> Result<Option<EmulatorProcess>, CliError> {
    may_stop(
        serial,
        &smix_capsule::runner::machine_leases().map_err(CliError::host)?,
    )?;
    smix_adb::AdbClient::new()
        .ensure_emulator_stopped(serial)
        .await
        .map_err(|e| CliError::adb_said(&e, format!("could not stop {serial}: {e}")))?;
    match settled(serial)? {
        Settled::Gone => Ok(None),
        Settled::Runs(process) => Ok(Some(process)),
        // told to quit and back on the list
        Settled::Listed => Err(CliError::said(
            smix_error::Cause::Device,
            format!("{serial} left adb after `emu kill` and is listed again, so it is not off"),
        )),
    }
}

/// Turn the emulator on `serial` off, whether or not adb lists it, and see
/// its process gone. The caller has asked whether it may.
pub(crate) async fn stop_emulator(serial: &str) -> Result<(), CliError> {
    let left = match settled(serial)? {
        Settled::Gone => None,
        Settled::Runs(process) => Some(process),
        Settled::Listed => stop_listed(serial).await?,
    };
    left.map_or(Ok(()), |process| end_process(serial, &process).map(drop))
}

/// What became of the emulator on `serial`, once one that runs without adb
/// has had its time to quit or return.
fn settled(serial: &str) -> Result<Settled, CliError> {
    let listed = || smix_adb::shutdown::listed(serial).map_err(|e| e.to_string());
    let waits = |process: &EmulatorProcess| {
        eprintln!(
            "waiting up to {}s for the emulator on {serial} to quit or to return to adb: its \
             process runs (pid {}, AVD `{}`) and adb lists no device for it",
            RETURN_WAIT.as_secs(),
            process.pid,
            process.avd
        );
    };
    // this machine's process table, or its adb
    emulator_process::settle(serial, RETURN_WAIT, listed, waits)
        .map_err(|why| CliError::host(format!("whether {serial} is off was not read: {why}")))
}

/// End the emulator that runs without adb, when it is the one on record.
fn end_process(serial: &str, process: &EmulatorProcess) -> Result<ProcIdentity, CliError> {
    let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
    let (signal, recorded) =
        emulator_process::end_recorded(serial, process, &leases, "sim shutdown")
            .map_err(CliError::host)?;
    let pid = recorded.pid;
    println!(
        "shutdown: {serial}: emulator process {pid} ended with {signal}; adb did not list \
         it, so no snapshot was saved"
    );
    Ok(recorded)
}

async fn ended(serial: &str, process: &EmulatorProcess) -> Result<Off, CliError> {
    let recorded = end_process(serial, process)?;
    forget_the_boot(serial);
    end_the_keeper(serial);
    Ok(Off {
        verified: crate::emulator_away::read_gone(&recorded, serial).await,
        ended: Some(recorded.pid),
    })
}

/// What a look at the device after the shutdown says about it.
fn read_off(running: Result<bool, String>, udid: &str, emulator: bool) -> Verified {
    let tool = if emulator { "adb" } else { "simctl" };
    match running {
        Ok(false) => Verified::read_as_asked(&running),
        Ok(true) => Verified::differs(
            smix_error::Cause::Device,
            smix_runner_wire::ReadValue::flag(true),
            format!("{tool} still lists {udid} as running"),
        ),
        Err(read) => Verified::unread(read),
    }
}

/// End the watch `SMIX_DEVICE_HOLD` started for `id`, now that the device
/// is off; say so when it could not be ended.
pub(crate) fn end_the_keeper(id: &str) {
    let Some(machine) = smix_lease::store::machine_root() else {
        return;
    };
    if let Some(warning) = after_shutdown(id, smix_lease::holder::keeper::stop_keeper(&machine, id))
    {
        eprintln!("{warning}");
    }
}

/// The line, if any, a shutdown that succeeded owes about the device's
/// watch.
fn after_shutdown(
    id: &str,
    stopped: Result<smix_lease::holder::keeper::KeeperStop, String>,
) -> Option<String> {
    stopped.err().map(|why| {
        format!(
            "warning: {id} is shut down, and the watch SMIX_DEVICE_HOLD started for it \
             was not ended: {why}"
        )
    })
}

/// Is the device on? When that could not be told, what was read instead.
async fn is_running(
    simctl: &smix_simctl::SimctlClient,
    udid: &str,
    emulator: bool,
) -> Result<bool, String> {
    if emulator {
        return smix_adb::AdbClient::new()
            .serial_is_listed(udid)
            .await
            .map_err(|e| format!("adb's device list was not read: {e}"));
    }
    listed_as_booted(simctl.list_devices().await.as_deref(), udid)
}

/// Whether simctl's device list says `udid` is booted.
fn listed_as_booted(
    devices: Result<&[smix_simctl::SimctlDevice], &smix_simctl::DeviceControlError>,
    udid: &str,
) -> Result<bool, String> {
    let devices = devices.map_err(|e| format!("simctl's device list was not read: {e}"))?;
    match devices.iter().find(|d| d.udid.eq_ignore_ascii_case(udid)) {
        Some(d) => Ok(d.state == "Booted"),
        None => Err(format!(
            "simctl no longer lists {udid}, so whether it is running was not read"
        )),
    }
}

/// The boot row records who may shut this device down. Once it is off,
/// the answer is nobody — leaving the row behind would have a later
/// teardown shut down a device this process never turned on.
pub(crate) fn forget_the_boot(udid: &str) {
    if let Ok(leases) = smix_capsule::runner::machine_leases()
        && let Err(e) = smix_lease::store::drop_resource_kind(
            &leases,
            udid,
            &smix_lease::Resource::Booted { by_us: true },
        )
    {
        eprintln!("warning: boot row not cleared from the device ledger: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::holder::keeper::KeeperStop;

    #[test]
    fn the_shutdown_read_can_match_differ_or_be_unread() {
        assert_eq!(
            read_off(Ok(true), "U", false),
            Verified::differs(
                smix_error::Cause::Device,
                smix_runner_wire::ReadValue::flag(true),
                "simctl still lists U as running",
            )
        );
        assert_eq!(read_off(Err("x".into()), "U", false), Verified::unread("x"));
        assert_eq!(read_off(Ok(false), "U", false), Verified::read_in_a_test());
    }

    #[test]
    fn a_watch_that_could_not_be_ended_is_said() {
        let w = after_shutdown("dev-1", Err("could not read process 7".into()))
            .expect("a watch left running is worth a line");
        assert!(
            w.contains("dev-1") && w.contains("could not read process 7"),
            "{w}"
        );
        assert!(w.contains("is shut down"), "{w}");
    }

    #[test]
    fn an_ended_stale_or_absent_watch_is_silent() {
        for s in [KeeperStop::Stopped, KeeperStop::Stale, KeeperStop::NoKeeper] {
            assert_eq!(after_shutdown("dev-1", Ok(s)), None, "{s:?}");
        }
    }

    #[test]
    fn a_device_still_listed_running_fails_the_shutdown() {
        let verified = read_off(Ok(true), "U", false);
        crate::outcome::held::result_fails_on_what_it_read(
            crate::outcome::changes::SIM_SHUTDOWN.done(None, verified),
            "sim shutdown",
        );
    }
}
