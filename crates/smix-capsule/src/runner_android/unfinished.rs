//! A bring-up that ends without a runner takes back what it started: the
//! instrumentation, the forward of the host port and the ledger row.

use super::*;

/// Start the instrumentation and wait for the runner to answer.
pub(super) fn runner_or_nothing(
    root: &Path,
    serial: &str,
    port: u16,
    opts: &UpOptions,
) -> Result<(), String> {
    let (mut child, log) = match spawn_instrumentation(root, serial, port, opts) {
        Ok(started) => started,
        Err(why) => return Err(take_back(serial, port, None, &why)),
    };
    match wait_for_health(&mut child, &log, port, opts.timeout_secs) {
        // `/health` says the HTTP server is alive, not that the automation
        // behind it sees anything: an instrumentation that crashed and was
        // restarted answers it while its windows are system UI and nothing
        // else, and every tree then reads as an app with no nodes. A runner
        // that answers and is refused here is this bring-up's to take back
        // like one that never answered: whatever answered on the port
        // before was stopped ahead of the instrumentation started above.
        Ok(()) => confirm_android_ready(serial, port, opts)
            .map_err(|why| take_back(serial, port, Some(&mut child), &why)),
        Err(why) => Err(take_back(serial, port, Some(&mut child), &why)),
    }
}

/// The failure `why`, with what became of the things this bring-up
/// started said after it.
///
/// `up` asked who holds the device before it installed anything, and a
/// device has one runner, so what is stopped here is the one this
/// bring-up started. Only the forward it made is removed.
fn take_back(
    serial: &str,
    port: u16,
    child: Option<&mut std::process::Child>,
    why: &str,
) -> String {
    let mut left = Vec::new();
    let recorded = child.as_ref().map(|child| child.id());
    let (mut runner_stays, mut forward_stays) = (false, false);
    if let Some(child) = child {
        // the host's side of `am instrument -w`; one that already ended
        // is only collected
        if let Err(e) = child.kill().and_then(|()| child.wait()) {
            runner_stays = true;
            left.push(format!(
                "`am instrument` (pid {}) could not be stopped: {e}",
                child.id()
            ));
        }
    }
    // a stop that adb accepted is read back from the device's process list
    match forwards::force_stop(serial)
        .map_err(String::from)
        .and_then(|()| smix_adb::packages::running(serial, TEST_PACKAGE))
    {
        Ok(false) => {}
        Ok(true) => {
            runner_stays = true;
            left.push(format!(
                "the runner's process is still on {serial} after `am force-stop {TEST_PACKAGE}`"
            ));
        }
        Err(e) => {
            runner_stays = true;
            left.push(e);
        }
    }
    if let Err(e) = smix_adb::forwarding::remove(serial, port) {
        forward_stays = true;
        left.push(e.to_string());
    }
    let pid = match recorded {
        Some(pid) => format!(", recorded as pid {pid}"),
        None => String::new(),
    };
    let stays = match (runner_stays, forward_stays) {
        (false, false) => None,
        (true, false) => Some(format!("the runner behind host port {port}{pid}")),
        (true, true) => Some(format!(
            "the runner behind host port {port}{pid}, and the adb forward of that port"
        )),
        (false, true) => Some(format!(
            "the adb forward of host port {port}; the runner itself is stopped"
        )),
    };
    let verdict = match stays {
        None => Ok(format!(
            "The runner this bring-up started was stopped and the forward of host port \
             {port} removed: nothing of it is running on {serial}. The runner's package \
             stays installed there."
        )),
        Some(stays) => Err(DownError::Failed(format!(
            "Not everything this bring-up started was taken back: {}. Left on {serial}: \
             {stays}. The ledger row is kept; `smix runner down --device {serial}` \
             finishes it.",
            left.join("; ")
        ))),
    };
    let rows = crate::runner::machine_leases().and_then(|leases| {
        settle_android_rows(&leases, serial, &verdict).map_err(|e| e.to_string())
    });
    let said = match verdict {
        Ok(said) => said,
        Err(e) => e.to_string(),
    };
    match rows {
        Ok(()) => format!("{why}\n{said}"),
        Err(e) => format!("{why}\n{said}\nThe ledger row for {serial} was not dropped: {e}"),
    }
}

fn wait_for_health(
    child: &mut std::process::Child,
    log: &Path,
    port: u16,
    timeout_secs: u64,
) -> Result<(), String> {
    let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(timeout_secs));
    loop {
        let look = deadline.look();
        // `am instrument -w` returns when the instrumentation does, so an
        // exit before /health ever answered is the runner having ended —
        // waiting out the rest of the timeout cannot change that.
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "the runner's instrumentation ended ({status}) before it answered /health \
                 on {port}.{}\nLog tail:\n{}",
                instrumentation_ended_because(&std::fs::read_to_string(log).unwrap_or_default())
                    .map(|why| format!(" {why}"))
                    .unwrap_or_default(),
                log_tail(log)
            ));
        }
        // health-not-a-decider: waits for the server to answer. That the
        // server answers is all this returns; whether the bring-up is
        // finished is the caller's to say, from what the automation sees.
        if health_ok(port) {
            return Ok(());
        }
        if deadline.passed_by(look) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }

    Err(format!(
        "runner did not become healthy within {timeout_secs}s.{}\nLog tail:\n{}",
        instrumentation_ended_because(&std::fs::read_to_string(log).unwrap_or_default())
            .map(|why| format!(" {why}"))
            .unwrap_or_default(),
        log_tail(log)
    ))
}
