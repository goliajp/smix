//! An emulator that is on this machine while adb will not carry a command
//! to it.
//!
//! After `sim boot` has returned, adb can stop listing an emulator's serial
//! for some seconds while its process stays; one such gap was read as a
//! kernel restart (a new boot id), and what started it was not read.
//! `sim boot` used to start a second emulator of the same AVD then, and
//! `sim shutdown` exited 1 and left the process holding the machine's
//! device budget. Both wait a bounded time for it to return; a shutdown
//! it does not return to ends the process, and only the process this
//! machine's ledger says smix started.

use crate::CliError;
use crate::device_resolve::not_answering;
use crate::outcome::Verified;
use smix_capsule::emulator_process::RETURN_WAIT;
use smix_error::Cause;
use smix_lease::ProcIdentity;
use smix_lease::holder::end::{end, still_there};
use smix_runner_wire::ReadValue;
use smix_simctl::registry::{DeviceKind, EmulatorAddress, RegisteredSim, Unanswering};
use std::time::Duration;

mod refuse;
use refuse::{refusal, to_end, wait_for_return};
#[cfg(test)]
mod after_the_wait_tests;

const POLL: Duration = Duration::from_secs(1);

/// Whether what this machine shows is this AVD's own emulator: a row that
/// named the AVD, or a process started for it. A row that named nothing and
/// that no process claims may be anybody's.
fn is_here(seen: &Unanswering) -> bool {
    match seen {
        Unanswering::Listed { .. } | Unanswering::Unlisted { .. } => true,
        Unanswering::Unnamed { pid, .. } => pid.is_some(),
    }
}

fn away(addr: &EmulatorAddress) -> bool {
    match addr {
        EmulatorAddress::NotAnswering { seen, .. } => is_here(seen),
        EmulatorAddress::At { .. }
        | EmulatorAddress::MovedTo { .. }
        | EmulatorAddress::NotRunning { .. }
        | EmulatorAddress::NoIdentityRecorded { .. } => false,
    }
}

/// What the wait says it is waiting for.
fn waiting_for(avd: &str, seen: &Unanswering) -> String {
    let what = match seen {
        Unanswering::Listed { serial, state } => {
            format!("adb lists {serial} as `{state}`")
        }
        Unanswering::Unnamed {
            serial,
            state,
            pid,
            unread,
        } => {
            let pid = pid.map_or_else(String::new, |pid| format!(" (pid {pid})"));
            let why = unread
                .as_ref()
                .map_or_else(String::new, |why| format!(" ({why})"));
            format!(
                "adb lists {serial} as `{state}` and the emulator{pid} did not say which AVD \
                 it runs{why}"
            )
        }
        Unanswering::Unlisted { pid, .. } => {
            format!("its emulator process is running (pid {pid}) and adb lists no device for it")
        }
    };
    format!(
        "waiting up to {}s for the emulator of `{avd}` to answer adb as `device`: {what}",
        RETURN_WAIT.as_secs()
    )
}

/// Where the emulator `sim` is once it has been given [`RETURN_WAIT`] to
/// return to adb; `first` unchanged when it was not away. An error when the
/// last list of the wait was not read.
async fn after_the_wait(
    device: &str,
    sim: &RegisteredSim,
    first: EmulatorAddress,
) -> Result<EmulatorAddress, CliError> {
    let EmulatorAddress::NotAnswering { avd, seen } = &first else {
        return Ok(first);
    };
    if !is_here(seen) {
        return Ok(first);
    }
    eprintln!("{}", waiting_for(avd, seen));
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let last = wait_for_return(first, || {
        let found = smix_target::Host::open(&cwd).alias_address(device, sim);
        found.map_err(crate::cmd::runner::whose::not_dialled)
    })
    .await;
    // this command's own look was taken before the wait
    crate::host::forget();
    last
}

/// For `sim boot`: the address to start or find the emulator at. An
/// emulator of this AVD that is here and stays away from adb is a failure
/// that names it, never a reason to start another.
pub(crate) async fn returned_for_boot(
    device: &str,
    sim: &RegisteredSim,
    first: EmulatorAddress,
) -> Result<EmulatorAddress, CliError> {
    match after_the_wait(device, sim, first).await? {
        EmulatorAddress::NotAnswering { avd, seen } if is_here(&seen) => {
            // the emulator is here and does not answer adb
            Err(CliError::said(
                smix_error::Cause::Device,
                format!(
                    "{} smix waited {}s for it and did not start a second emulator for `{avd}`. \
                     `smix sim shutdown --device {device}` ends one smix started that stays \
                     this way.",
                    not_answering(device, &avd, seen),
                    RETURN_WAIT.as_secs()
                ),
            ))
        }
        addr => Ok(addr),
    }
}

/// For `sim boot`: whether an emulator that runs on `serial`'s port without
/// adb is back once it was waited for; `room` is asked before `false` is
/// said of one that quit in the wait, whose memory another boot can have
/// taken. `false` too when none was there. One that stays is a failure that
/// names it, never a reason to start another on its port.
pub(crate) async fn returned_to_port(
    device: &str,
    serial: &str,
    room: impl AsyncFnOnce() -> Result<(), CliError>,
) -> Result<bool, CliError> {
    use smix_capsule::emulator_process::{Settled, left_running, settle};
    let ready = || {
        let listed = smix_adb::ready_serials().map_err(|e| e.to_string())?;
        Ok(listed.iter().any(|s| s == serial))
    };
    let mut waited = false;
    let waits = |process: &smix_adb::EmulatorProcess| {
        waited = true;
        eprintln!(
            "{}",
            waiting_for(
                &process.avd,
                &Unanswering::Unlisted {
                    pid: process.pid,
                    serial: Some(serial.to_string()),
                }
            )
        );
    };
    match settle(serial, RETURN_WAIT, ready, waits) {
        Ok(Settled::Gone) => gone_from_the_port(waited, room).await.map(|()| false),
        Ok(Settled::Listed) => Ok(true),
        Ok(Settled::Runs(process)) => {
            let why = format!(
                "smix did not start a second emulator on that port. `smix sim shutdown --device \
                 {device}` ends one smix started that stays this way."
            );
            // the emulator is here and does not answer adb
            Err(CliError::said(
                Cause::Device,
                left_running(serial, &process, &why),
            ))
        }
        Err(why) => Err(CliError::host(format!(
            "whether an emulator already runs on {serial}'s port was not read: {why}"
        ))),
    }
}

/// An emulator may start on a port whose own has gone: there is `room`
/// for it, asked again when this command `waited` since it last asked.
async fn gone_from_the_port(
    waited: bool,
    room: impl AsyncFnOnce() -> Result<(), CliError>,
) -> Result<(), CliError> {
    if !waited {
        return Ok(());
    }
    // this command's own look was taken before the wait
    crate::host::forget();
    room().await
}

/// An emulator ended by its process.
pub(crate) struct Ended {
    /// The serial its ledger is kept under.
    pub(crate) serial: String,
    pub(crate) pid: u32,
    pub(crate) verified: Verified,
}

/// For `sim shutdown`: end the emulator `device` names when its process is
/// here, adb lists no device for it after the wait, and this machine's
/// ledger says smix started that process. `None` when the ordinary
/// shutdown applies: the device is not such an emulator, or returned.
pub(crate) async fn shutdown(device: &str) -> Result<Option<Ended>, CliError> {
    let Some(sim) = crate::lookup_registered(device)
        .filter(|s| s.kind == DeviceKind::Emulator && crate::alias_needs_identity_check(device))
    else {
        return Ok(None);
    };
    let first = crate::emulator_alias_address(device, &sim)?;
    if !away(&first) {
        return Ok(None);
    }
    let (avd, pid, serial) = match after_the_wait(device, &sim, first).await? {
        EmulatorAddress::NotAnswering {
            avd,
            seen: Unanswering::Unlisted { pid, serial },
        } => (avd, pid, serial.unwrap_or_else(|| sim.udid.clone())),
        EmulatorAddress::NotAnswering {
            seen: Unanswering::Listed { .. } | Unanswering::Unnamed { .. },
            ..
        }
        | EmulatorAddress::At { .. }
        | EmulatorAddress::MovedTo { .. }
        | EmulatorAddress::NotRunning { .. }
        | EmulatorAddress::NoIdentityRecorded { .. } => return Ok(None),
    };
    let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
    let recorded = to_end(device, &avd, pid, &serial, &leases)?;
    let signal = end(&recorded).map_err(|why| refusal(device, &avd, pid, why))?;
    println!(
        "shutdown: {serial}: emulator process {pid} ended with {signal}; adb did not list \
         it, so no snapshot was saved"
    );
    crate::sim_shutdown::forget_the_boot(&serial);
    crate::sim_shutdown::end_the_keeper(&serial);
    let verified = read_gone(&recorded, &serial).await;
    Ok(Some(Ended {
        serial,
        pid,
        verified,
    }))
}

/// Read that the process is gone and adb does not list the serial.
pub(crate) async fn read_gone(proc: &ProcIdentity, serial: &str) -> Verified {
    let process = still_there(proc);
    let listed = smix_adb::AdbClient::new().serial_is_listed(serial).await;
    gone(proc.pid, serial, process, listed)
}

/// Verified only by both reads: the process is not there, and adb does
/// not list the serial.
fn gone<E: std::fmt::Display>(
    pid: u32,
    serial: &str,
    process: Result<bool, String>,
    listed: Result<bool, E>,
) -> Verified {
    match (&process, &listed) {
        (Ok(false), Ok(false)) => Verified::read_as_asked(&listed),
        (Ok(true), _) => Verified::differs(
            Cause::Host,
            ReadValue::flag(true),
            format!("pid {pid} is still running"),
        ),
        (_, Ok(true)) => Verified::differs(
            Cause::Device,
            ReadValue::flag(true),
            format!("adb lists {serial}"),
        ),
        (Err(e), _) => Verified::unread(e.clone()),
        (_, Err(e)) => Verified::unread(format!("adb's device list was not read: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_emulator_of_this_avd_is_waited_for() {
        let unlisted = Unanswering::Unlisted {
            pid: 7,
            serial: None,
        };
        let unnamed = |pid| Unanswering::Unnamed {
            serial: "emulator-6556".into(),
            state: "device".into(),
            pid,
            unread: None,
        };
        assert!(is_here(&unlisted));
        assert!(is_here(&unnamed(Some(7))));
        assert!(!is_here(&unnamed(None)));
        let said = waiting_for("pixel_avd", &unlisted);
        assert!(
            said.contains("up to 30s") && said.contains("`pixel_avd`") && said.contains("pid 7"),
            "{said}"
        );
    }

    #[test]
    fn gone_is_verified_only_when_the_process_and_the_serial_are_both_read_absent() {
        let adb = |listed: bool| Ok::<bool, String>(listed);
        assert_eq!(
            gone(7, "emulator-6556", Ok(false), adb(false)),
            Verified::read_in_a_test()
        );
        assert_eq!(
            gone(7, "emulator-6556", Ok(true), adb(false)),
            Verified::differs(Cause::Host, ReadValue::flag(true), "pid 7 is still running")
        );
        assert_eq!(
            gone(7, "emulator-6556", Ok(false), adb(true)),
            Verified::differs(
                Cause::Device,
                ReadValue::flag(true),
                "adb lists emulator-6556"
            )
        );
        assert_eq!(
            gone(7, "emulator-6556", Err("no table".into()), adb(false)),
            Verified::unread("no table")
        );
        assert_eq!(
            gone(7, "emulator-6556", Ok(false), Err::<bool, _>("no adb")),
            Verified::unread("adb's device list was not read: no adb")
        );
    }

    #[tokio::test]
    async fn room_for_a_boot_is_asked_again_after_a_wait() {
        let full = async || Err(CliError::host("no room".to_string()));
        assert!(gone_from_the_port(false, full).await.is_ok());
        let refused = gone_from_the_port(true, full).await;
        assert!(refused.is_err_and(|e| e.to_string().contains("no room")));
    }

    #[test]
    fn a_process_still_running_after_the_end_fails_it() {
        let verified = gone(4100, "emulator-5998", Ok(true), Ok::<bool, String>(false));
        crate::outcome::held::result_fails_on_what_it_read(
            crate::outcome::changes::SIM_SHUTDOWN.done(None, verified),
            "sim shutdown",
        );
    }
}
