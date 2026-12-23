//! The `xcodebuild` a bring-up started, written into the device's ledger,
//! and what becomes of it when it cannot stay there.

use super::*;
use crate::runner_rows::{RowKind, abandon, gives_way, take_back_runner_row};
use smix_lease::ProcIdentity;

/// Record `child` as `udid`'s runner on `port`, then look at the port once
/// more: another bring-up may have recorded its own there since the first
/// look. A child that is not recorded, or gives way, is ended here; any
/// other is given back as its row names it.
pub(super) fn record(
    ledger: &smix_lease::store::LeaseDir,
    udid: &str,
    port: u16,
    child: &mut std::process::Child,
    bundle: Option<&str>,
    log: &Path,
    target: RunnerTarget<'_>,
) -> Result<ProcIdentity, AttemptError> {
    let proc = record_runner_lease(ledger, udid, port, child.id(), bundle, log, target)
        .map_err(|e| AttemptError::Ledger(abandon(child, &e)))?;
    let take_back = || take_back_runner_row(ledger, udid, &proc);
    match gives_way(ledger, port, udid, RowKind::Runner, child, take_back) {
        Some(why) => Err(AttemptError::PortRecordedForAnother(why)),
        None => {
            // at once: the runner answers only much later, and this process
            // can be ended before it does
            if let Err(why) = crate::capsule_runner::started(ledger, udid, &proc) {
                eprintln!(
                    "warning: the capsule recorded on {udid} does not name its restarted runner, \
                     so `smix capsule down` will refuse it: {why}"
                );
            }
            Ok(proc)
        }
    }
}
