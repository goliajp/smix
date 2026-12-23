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

/// The process to end for `device` once the wait is over, as
/// [`smix_capsule::emulator_process::to_end`] judges it.
pub(super) fn to_end(
    device: &str,
    avd: &str,
    pid: u32,
    serial: &str,
    leases: &smix_lease::store::LeaseDir,
) -> Result<ProcIdentity, CliError> {
    smix_capsule::emulator_process::to_end(serial, avd, pid, leases, "sim shutdown")
        .map_err(|why| refusal(device, avd, pid, why))
}
