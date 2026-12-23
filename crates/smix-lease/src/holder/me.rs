//! This process, as a ledger row names it.

use super::{identify_checked, redacted_args};
use crate::ProcIdentity;

/// This process, as the ledger will record it.
///
/// The start time comes from the process table, so that what is written
/// is the string a later probe reads back.
pub fn identify_self() -> ProcIdentity {
    let pid = std::process::id();
    let why = match identify_checked(pid) {
        Ok(Some(me)) => return me,
        Ok(None) => "the process table does not list it".to_string(),
        Err(e) => e.to_string(),
    };
    eprintln!(
        "smix: this process's start time could not be read ({why}); a ledger row it writes \
         names no start time, and another process may take over what it holds"
    );
    ProcIdentity {
        pid,
        // An empty start time compares equal to nothing, so a ledger
        // written this way is reclaimable rather than permanently held.
        started_at: String::new(),
        cmd: redacted_args(
            std::env::args()
                .collect::<Vec<_>>()
                .iter()
                .map(String::as_str),
        ),
    }
}
