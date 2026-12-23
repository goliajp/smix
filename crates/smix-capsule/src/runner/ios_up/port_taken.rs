use super::*;

/// Refuses a port the ledgers give to another device's runner or forward,
/// answering or not: a second one there leaves both of them unable to say
/// which of the two answers.
pub(super) fn port_is_free_of_others(
    ledger: &smix_lease::store::LeaseDir,
    port: u16,
    udid: &str,
) -> Result<(), UpError> {
    let on = crate::runner_rows::live_on_port_except(ledger, port, udid);
    if let Some(other) = on.row() {
        return Err(UpError::PortRecordedForAnother {
            port,
            device: other.device.clone(),
            what: other.what,
            pid: other.pid,
            message: other.up_refusal(ledger, port, udid),
        });
    }
    // one damaged file of an unrelated device does not stop every bring-up
    for unread in &on.unread {
        eprintln!("{}", unread.passed_by_up(port));
    }
    Ok(())
}
