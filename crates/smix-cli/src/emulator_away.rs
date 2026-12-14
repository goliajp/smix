//! An emulator that is on this machine while adb will not carry a command
//! to it.
//!
//! A guest that restarts after a boot from a snapshot leaves adb for some
//! seconds while its process stays. `sim boot` used to start a second
//! emulator of the same AVD then, and `sim shutdown` exited 1 and left the
//! process holding the machine's device budget. Both wait a bounded time
//! for it to return; a shutdown it does not return to ends the process,
//! and only the process this machine's ledger says smix started.

use crate::CliError;
use crate::device_resolve::not_answering;
use crate::outcome::Verified;
use smix_error::Cause;
use smix_lease::holder::{self, Refusal};
use smix_lease::{Lease, ProcIdentity, Resource};
use smix_runner_wire::ReadValue;
use smix_simctl::registry::{DeviceKind, EmulatorAddress, RegisteredSim, Unanswering};
use std::time::Duration;

mod end;
use end::{end, still_there};
#[cfg(test)]
mod after_the_wait_tests;

/// How long an emulator that left adb is given to return.
const RETURN_WAIT: Duration = Duration::from_secs(30);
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
/// return to adb; `first` unchanged when it was not away.
async fn after_the_wait(sim: &RegisteredSim, first: EmulatorAddress) -> EmulatorAddress {
    let EmulatorAddress::NotAnswering { avd, seen } = &first else {
        return first;
    };
    if !is_here(seen) {
        return first;
    }
    eprintln!("{}", waiting_for(avd, seen));
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let last = wait_for_return(first, || {
        smix_target::Host::open(&cwd).emulator_address(sim)
    })
    .await;
    // this command's own look was taken before the wait
    crate::host::forget();
    last
}

/// `look` once a [`POLL`] until it reads the emulator back or
/// [`RETURN_WAIT`] has passed on tokio's clock; the last read either way.
async fn wait_for_return(
    first: EmulatorAddress,
    mut look: impl FnMut() -> EmulatorAddress,
) -> EmulatorAddress {
    let until = tokio::time::Instant::now() + RETURN_WAIT;
    let mut last = first;
    while tokio::time::Instant::now() < until {
        tokio::time::sleep(POLL).await;
        last = look();
        if !away(&last) {
            break;
        }
    }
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
    match after_the_wait(sim, first).await {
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
    let first = crate::emulator_alias_address(&sim);
    if !away(&first) {
        return Ok(None);
    }
    let (avd, pid, serial) = match after_the_wait(&sim, first).await {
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

/// A refusal to end the process `pid`: what was seen after the wait, then
/// `why`. Each refusal is a ledger, a holder or a process of this machine's.
fn refusal(device: &str, avd: &str, pid: u32, why: String) -> CliError {
    CliError::host(format!(
        "{device} names the AVD `{avd}`, whose emulator process is running (pid {pid}) and \
         adb lists no device for it {}s after smix began waiting. {why}",
        RETURN_WAIT.as_secs()
    ))
}

/// The process to end for `device` once the wait is over: the one the
/// ledgers in `leases` say smix started as `avd`'s emulator, still alive as
/// `pid`, and that no other live process holds.
fn to_end(
    device: &str,
    avd: &str,
    pid: u32,
    serial: &str,
    leases: &smix_lease::store::LeaseDir,
) -> Result<ProcIdentity, CliError> {
    let refuse = |why: String| refusal(device, avd, pid, why);
    let lease = smix_lease::store::read(leases, serial).map_err(|e| {
        refuse(format!(
            "The ledger of {serial} could not be read ({e}), so nothing was ended."
        ))
    })?;
    let Some(recorded) = lease.as_ref().and_then(|l| started_by_smix(l, avd)) else {
        return Err(refuse(
            "This machine's ledger has no record that smix started this process, so nothing \
             was ended: whoever started it stops it."
                .to_string(),
        ));
    };
    // ending the process ends whatever runs on the device
    holder_allows(serial, holder::foreign_holder(leases, serial)).map_err(&refuse)?;
    let live = holder::probe_checked(recorded).map_err(|e| {
        refuse(format!(
            "The process table could not be read ({e}), so nothing was ended."
        ))
    })?;
    if !is_the_recorded(pid, recorded, live) {
        return Err(refuse(format!(
            "pid {pid} is not the process smix recorded starting for `{avd}` (pid {}, started \
             {}), so nothing was ended.",
            recorded.pid, recorded.started_at
        )));
    }
    Ok(recorded.clone())
}

/// The process the ledger says smix started as this AVD's emulator.
fn started_by_smix<'a>(lease: &'a Lease, avd: &str) -> Option<&'a ProcIdentity> {
    let booted = lease
        .known_resources()
        .any(|r| matches!(r, Resource::Booted { by_us: true }));
    let started = lease.known_resources().find_map(|r| {
        if let Resource::Emulator {
            avd: of,
            proc: Some(started),
            ..
        } = r
            && of == avd
        {
            Some(started)
        } else {
            None
        }
    });
    started.filter(|_| booted)
}

/// Whether the live process `pid`, whose command line names the AVD, is
/// the one recorded: the same pid, and the start time the ledger kept.
fn is_the_recorded(pid: u32, recorded: &ProcIdentity, live: smix_lease::HolderProbe) -> bool {
    recorded.pid == pid && live.pid_exists && live.identity_matches
}

/// Why the emulator on `serial` may not be ended now: the check every
/// action that ends somebody's run goes through.
fn holder_allows(
    serial: &str,
    read: Result<Option<ProcIdentity>, holder::HolderUnreadable>,
) -> Result<(), String> {
    match holder::may_end(read, false) {
        Ok(()) => Ok(()),
        Err(Refusal::Foreign(by)) => Err(format!(
            "{serial} is held by pid {} (`{}`), which is still alive, so nothing was ended. \
             `smix lease status --device {serial}` says what it has open.",
            by.pid, by.cmd
        )),
        Err(Refusal::Unreadable(u)) => Err(u.refusal("sim shutdown")),
    }
}

/// Read that the process is gone and adb does not list the serial.
async fn read_gone(proc: &ProcIdentity, serial: &str) -> Verified {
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

    fn somebody(pid: u32) -> ProcIdentity {
        ProcIdentity {
            pid,
            started_at: "Thu Jan  1 00:00:00 2026".into(),
            cmd: "smix run flow.yaml".into(),
        }
    }

    #[test]
    fn a_holder_that_is_alive_or_was_not_read_stops_the_ending() {
        assert_eq!(holder_allows("emulator-6556", Ok(None)), Ok(()));
        let held = holder_allows("emulator-6556", Ok(Some(somebody(4242)))).expect_err("held");
        assert!(
            held.contains("emulator-6556 is held by pid 4242 (`smix run flow.yaml`)")
                && held.contains("nothing was ended"),
            "{held}"
        );
        let unread = holder_allows(
            "emulator-6556",
            Err(holder::HolderUnreadable {
                device: "emulator-6556".into(),
                why: "the process table did not answer".into(),
                ledger: None,
                pid: Some(4242),
            }),
        )
        .expect_err("a holder that was not read is not nobody");
        assert!(
            unread.contains("sim shutdown stopped: cannot tell who holds emulator-6556")
                && unread.contains("the process table did not answer")
                && unread.contains("nothing was ended"),
            "{unread}"
        );
    }

    fn ledger(rows: Vec<Resource>) -> Lease {
        Lease {
            device_id: "emulator-6556".into(),
            holder: somebody(1),
            acquired_at: String::new(),
            heartbeat_at: String::new(),
            resources: rows.into_iter().map(smix_lease::Row::Known).collect(),
        }
    }

    fn emulator(avd: &str, proc: Option<ProcIdentity>) -> Resource {
        Resource::Emulator {
            avd: avd.into(),
            console_log: None,
            proc,
        }
    }

    #[test]
    fn only_a_boot_by_smix_with_the_process_of_this_avd_is_a_record() {
        let ours = Resource::Booted { by_us: true };
        let found = Resource::Booted { by_us: false };
        let p = somebody(77);
        let both = ledger(vec![ours.clone(), emulator("phone", Some(p.clone()))]);
        assert_eq!(started_by_smix(&both, "phone"), Some(&p));
        // the row of another AVD, a name this one is a prefix of included
        assert_eq!(started_by_smix(&both, "phone_2"), None);
        assert_eq!(started_by_smix(&both, "pho"), None);
        // found running, not started
        let adopted = ledger(vec![found, emulator("phone", Some(p.clone()))]);
        assert_eq!(started_by_smix(&adopted, "phone"), None);
        // a row that kept no process
        let old = ledger(vec![ours.clone(), emulator("phone", None)]);
        assert_eq!(started_by_smix(&old, "phone"), None);
        // the process without the boot
        let unbooted = ledger(vec![emulator("phone", Some(p))]);
        assert_eq!(started_by_smix(&unbooted, "phone"), None);
    }

    #[test]
    fn the_recorded_process_is_the_same_pid_with_the_same_start() {
        let recorded = somebody(77);
        let probe = |pid_exists, identity_matches| smix_lease::HolderProbe {
            pid_exists,
            identity_matches,
        };
        assert!(is_the_recorded(77, &recorded, probe(true, true)));
        assert!(!is_the_recorded(78, &recorded, probe(true, true)));
        assert!(!is_the_recorded(77, &recorded, probe(true, false)));
        assert!(!is_the_recorded(77, &recorded, probe(false, false)));
    }
}
