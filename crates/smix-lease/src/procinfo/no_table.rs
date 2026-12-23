//! A platform with no process table this process may read — iOS, where
//! these crates are built into the SDK's library. `ps` did not run there
//! either, so nothing about a holder can be checked and every ownership
//! decision there stops.

use super::ProcUnreadable;
use crate::store::PsFacts;

fn none() -> ProcUnreadable {
    ProcUnreadable("no process table on this platform".into())
}

pub(super) fn argv(_pid: u32) -> Option<Vec<String>> {
    None
}

pub(super) fn facts(_pid: u32) -> Result<Option<PsFacts>, ProcUnreadable> {
    Err(none())
}

pub(super) fn parent(_pid: u32) -> Result<Option<u32>, ProcUnreadable> {
    Err(none())
}

pub(super) fn started_us(_pid: u32) -> Result<Option<i64>, ProcUnreadable> {
    Err(none())
}
