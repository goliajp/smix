//! What `lease reconcile` left on a device that the next command may take:
//! each row of its ledger, and why it was not closed.

use serde::Serialize;
use smix_capsule::runner::{HealthDetail, health_detail};
use smix_lease::store::LeaseDir;
use smix_lease::{Lease, Resource, kept_because, process_of, served_port};

/// One row left in the ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Kept {
    pub(super) device: String,
    pub(super) kind: String,
    pub(super) pid: Option<u32>,
    pub(super) port: Option<u16>,
    /// What the runner on `port` says of its own start.
    pub(super) started_at_ms: Option<u64>,
    pub(super) why: &'static str,
}

/// The rows `lease` keeps, in its order.
pub(super) fn rows(leases: &LeaseDir, lease: &Lease) -> Vec<Kept> {
    lease
        .known_resources()
        .filter_map(|r| {
            let why = kept_because(r)?;
            Some(Kept {
                device: lease.device_id.clone(),
                kind: smix_lease::owners::kind_of(r),
                pid: process_of(r).map(|p| p.pid),
                port: served_port(r),
                started_at_ms: runner_start(leases, &lease.device_id, r),
                why,
            })
        })
        .collect()
}

/// When the service of a runner's row began serving. A port another
/// device's ledger records too may be answered by that one, so it is not
/// asked.
fn runner_start(leases: &LeaseDir, device: &str, r: &Resource) -> Option<u64> {
    let (Resource::Runner { port, .. } | Resource::AndroidRunner { port, .. }) = r else {
        return None;
    };
    let on = smix_capsule::runner_rows::live_on_port_except(leases, *port, device);
    if on.first().is_some() {
        return None;
    }
    match health_detail(*port) {
        HealthDetail::Said(health) => health.started_at_ms,
        HealthDetail::NoAnswer | HealthDetail::CutShort => None,
    }
}
