//! The `xcodebuild` a bring-up started, written into the device's ledger,
//! and what becomes of it when it cannot stay there.

use super::*;
use crate::runner_rows::{RowKind, abandon, gives_way, take_back_runner_row};

/// Record `child` as `udid`'s runner on `port`, then look at the port once
/// more: another bring-up may have recorded its own there since the first
/// look. A child that is not recorded, or gives way, is ended here.
pub(super) fn record(
    ledger: &smix_lease::store::LeaseDir,
    udid: &str,
    port: u16,
    child: &mut std::process::Child,
    bundle: Option<&str>,
    log: &Path,
    target: RunnerTarget<'_>,
) -> Result<(), AttemptError> {
    if let Err(e) = record_runner_lease(ledger, udid, port, child.id(), bundle, log, target) {
        return Err(AttemptError::Ledger(abandon(child, &e)));
    }
    let take_back = || take_back_runner_row(ledger, udid);
    match gives_way(ledger, port, udid, RowKind::Runner, child, take_back) {
        Some(why) => Err(AttemptError::PortRecordedForAnother(why)),
        None => Ok(()),
    }
}
