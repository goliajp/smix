use super::process::{exited_within, still_the_same};
use super::*;
use std::time::Duration;

/// Stop the supervisor sidecar.
///
/// Emitted before the runner it watches, and the order is the whole
/// point: a supervisor's job is to bring a dead runner back, so stopping
/// the runner while its supervisor is alive is a teardown that undoes
/// itself. `runner.rs` learned this once already and cascades the
/// supervisor first; the ledger encodes the same order so a reconcile
/// running hours later does not have to rediscover it.
///
/// SIGTERM then SIGKILL after 5 s, the same ladder `runner::down` uses.
pub(super) fn stop_supervisor(
    proc: &ProcIdentity,
    refusal: impl Fn() -> Option<String>,
) -> Outcome {
    if let Err(o) = still_the_same(proc) {
        return o;
    }
    if let Some(why) = refusal() {
        return Outcome::Refused(why);
    }
    let term = crate::runner::signal(proc.pid, "-TERM");
    if exited_within(proc.pid, Duration::from_secs(5), Duration::from_millis(250)) {
        return Outcome::Closed(format!("supervisor pid {} stopped", proc.pid));
    }
    if let Err(o) = still_the_same(proc) {
        return o;
    }
    if let Some(why) = refusal() {
        return Outcome::Refused(why);
    }
    if let Err(e) = crate::runner::signal(proc.pid, "-9") {
        return Outcome::Failed(CloseFailure::SupervisorNotKilled {
            pid: proc.pid,
            term: term.err(),
            error: e,
        });
    }
    Outcome::Closed(format!(
        "supervisor pid {} ignored SIGTERM for 5s — escalated to SIGKILL",
        proc.pid
    ))
}
