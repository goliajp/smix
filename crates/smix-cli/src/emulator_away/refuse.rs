//! The wait for an emulator to return to adb, and what decides whether
//! `sim shutdown` may end its process once that wait is over.

use super::*;

/// `look` once a [`POLL`] until it reads the emulator back or
/// [`RETURN_WAIT`] has passed on tokio's clock; the last read either way. A
/// list adb did not give in between is looked for again.
pub(super) async fn wait_for_return<E>(
    first: EmulatorAddress,
    mut look: impl FnMut() -> Result<EmulatorAddress, E>,
) -> Result<EmulatorAddress, E> {
    let until = tokio::time::Instant::now() + RETURN_WAIT;
    let mut last = Ok(first);
    while tokio::time::Instant::now() < until {
        tokio::time::sleep(POLL).await;
        last = look();
        if last.as_ref().is_ok_and(|found| !away(found)) {
            break;
        }
    }
    last
}

/// A refusal to end the process `pid`: what was seen after the wait, then
/// `why`. Each refusal is a ledger, a holder or a process of this machine's.
pub(super) fn refusal(device: &str, avd: &str, pid: u32, why: String) -> CliError {
    CliError::host(format!(
        "{device} names the AVD `{avd}`, whose emulator process is running (pid {pid}) and \
         adb lists no device for it {}s after smix began waiting. {why}",
        RETURN_WAIT.as_secs()
    ))
}

/// The process to end for `device` once the wait is over: the one the
/// ledgers in `leases` say smix started as `avd`'s emulator, still alive as
/// `pid`, and that no other live process holds.
pub(super) fn to_end(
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
