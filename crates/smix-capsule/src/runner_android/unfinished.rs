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
        Ok(()) => confirm_android_ready(serial, port, opts),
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
    if let Some(child) = child {
        // the host's side of `am instrument -w`; one that already ended
        // is only collected
        if let Err(e) = child.kill().and_then(|()| child.wait()) {
            left.push(format!(
                "`am instrument` (pid {}) could not be stopped: {e}",
                child.id()
            ));
        }
    }
    if let Err(e) = forwards::force_stop(serial) {
        left.push(e);
    }
    if let Err(e) = smix_adb::forwarding::remove(serial, port) {
        left.push(e);
    }
    let verdict = if left.is_empty() {
        Ok(format!(
            "The instrumentation was stopped and the forward of host port {port} removed."
        ))
    } else {
        Err(DownError::Failed(format!(
            "Not everything this bring-up started was taken back: {}. The ledger row is \
             kept; `smix runner down --device {serial}` finishes it.",
            left.join("; ")
        )))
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
        // health-decider: whether the wait for the server is over — deferred:
        // whether the automation behind it sees an app is asked by the caller
        // as soon as this returns, so that a wait that ends without a server
        // and a server whose session is blind are taken back differently.
        if health_ok(port) {
            // `/health` says the HTTP server is alive. It does not say
            // the automation behind it can see anything, and those come
            // apart: an instrumentation that crashed on
            // `getUiAutomationWithRetry` and was restarted answers
            // /health perfectly while `getWindows()` returns the
            // SystemUI windows and nothing else. Every tree then looks
            // like an app with no accessibility nodes — which is how a
            // consumer spent several rounds driving by pixel, and how
            // this repository's own Android gate went red on Settings
            // right after a crashed runner.
            //
            // An application window is the thing to check for, because
            // there is always one: the launcher owns one on the home
            // screen. Only-SystemUI is not a state to report success on.
            // The screen first, for the same reason as on the path above:
            // only after a shade has been ruled out does "only system UI"
            // mean what the refusal below says it means.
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
