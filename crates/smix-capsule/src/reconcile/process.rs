use super::{CloseFailure, Outcome};
use smix_lease::ProcIdentity;
use std::time::Duration;

/// Is this pid still the process the ledger recorded?
pub(super) fn still_the_same(recorded: &ProcIdentity) -> Result<bool, Outcome> {
    // unreadable is a failure, not a skip: a skip counts as clean
    let probe = smix_lease::holder::probe_checked(recorded).map_err(|e| {
        Outcome::Failed(CloseFailure::ProcessUnread {
            pid: recorded.pid,
            error: e,
        })
    })?;
    if !probe.pid_exists {
        return Err(Outcome::AlreadyGone(format!(
            "pid {} already exited",
            recorded.pid
        )));
    }
    if !probe.identity_matches {
        return Err(Outcome::Skipped(format!(
            "pid {} is alive but is no longer the recorded process — not signalled",
            recorded.pid
        )));
    }
    Ok(true)
}

/// Whether `pid` is gone within `limit`, asked every `step`. Timed rather
/// than counted: a count of asks left the wait as long as the asks took,
/// and on a loaded machine one `ps` takes far longer than the step.
pub(super) fn exited_within(pid: u32, limit: Duration, step: Duration) -> bool {
    let deadline = smix_adb::wait::Deadline::after(limit);
    loop {
        let look = deadline.look();
        // a pid that cannot be read has not been seen to exit
        if smix_lease::holder::identify_checked(pid).is_ok_and(|p| p.is_none()) {
            return true;
        }
        if deadline.passed_by(look) {
            return false;
        }
        std::thread::sleep(step);
    }
}

/// SIGINT and wait, so a `simctl` recording flushes its mp4 trailer.
///
/// The wait is the point: SIGINT then walking away leaves the encoder
/// mid-flush, which is the truncated file the hard kill would have
/// produced anyway.
pub(super) fn stop_recording(path: &str, proc: &ProcIdentity) -> Outcome {
    if let Err(o) = still_the_same(proc) {
        return o;
    }
    // This crate denies unsafe; signalling goes through the same
    // `kill` shell-out `runner.rs` uses, so there is one spelling of
    // "send a signal" in here rather than two.
    let sent = crate::runner::signal(proc.pid, "-INT");
    if exited_within(
        proc.pid,
        Duration::from_secs(10),
        Duration::from_millis(100),
    ) {
        return Outcome::Closed(format!("recording stopped, {path} kept its trailer"));
    }
    if let Err(e) = sent {
        return Outcome::Failed(CloseFailure::RecordingNotInterrupted {
            pid: proc.pid,
            path: path.to_string(),
            error: e,
        });
    }
    Outcome::Failed(CloseFailure::RecordingIgnoredInterrupt {
        pid: proc.pid,
        path: path.to_string(),
    })
}

/// Stop a port forwarder.
///
/// The listener lives inside a process, so ending the process ends it.
/// SIGTERM rather than SIGINT: nothing is buffering output that needs
/// flushing, and a forwarder that has already gone with its process is
/// the ordinary case, not a failure.
pub(crate) fn stop_port_forward(local_port: u16, proc: &ProcIdentity) -> Outcome {
    if let Err(o) = still_the_same(proc) {
        return o;
    }
    let sent = crate::runner::signal(proc.pid, "-TERM");
    if exited_within(proc.pid, Duration::from_secs(5), Duration::from_millis(250)) {
        return Outcome::Closed(format!("port forward on {local_port} stopped"));
    }
    if let Err(e) = sent {
        return Outcome::Failed(CloseFailure::ForwardNotSignalled {
            local_port,
            error: e,
        });
    }
    Outcome::Failed(CloseFailure::ForwardIgnoredTerm {
        local_port,
        pid: proc.pid,
    })
}
