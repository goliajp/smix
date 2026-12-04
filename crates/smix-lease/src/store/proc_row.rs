//! The ledger row for a process this one just started.

use crate::ProcIdentity;

/// The ledger row for a process this one just started, from one
/// [`crate::holder::identify_checked`] of its pid.
///
/// # Errors
///
/// The process table could not answer, or the process had already
/// exited: a row with no start time matches nothing, and the runner it
/// stood for would be invisible to every later teardown.
pub fn proc_row(
    pid: u32,
    identified: Result<Option<ProcIdentity>, crate::procinfo::ProcUnreadable>,
) -> Result<ProcIdentity, String> {
    match identified {
        Ok(Some(proc)) => Ok(proc),
        Ok(None) => Err(format!(
            "pid {pid} exited before it could be recorded in the ledger"
        )),
        Err(e) => Err(format!(
            "pid {pid} could not be recorded in the ledger: {e}"
        )),
    }
}
