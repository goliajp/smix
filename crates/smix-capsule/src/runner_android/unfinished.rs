//! A bring-up that ends without a runner takes back what it started: the
//! instrumentation, the forward of the host port and the ledger row.

use super::*;

/// Start the instrumentation and wait for the runner to answer.
pub(super) fn runner_or_nothing(
    root: &Path,
    serial: &str,
    port: u16,
    opts: &UpOptions,
) -> Result<(), AndroidUpError> {
    let (mut child, log) = match spawn_instrumentation(root, serial, port, opts) {
        Ok(started) => started,
        Err(why) => return Err(take_back(serial, port, None, AndroidUpError::Start(why))),
    };
    match wait_for_health(&mut child, &log, serial, port, opts.timeout_secs) {
        // `/health` says the HTTP server is alive, not that the automation
        // behind it sees anything: an instrumentation that crashed and was
        // restarted answers it while its windows are system UI and nothing
        // else, and every tree then reads as an app with no nodes. A runner
        // that answers and is refused here is this bring-up's to take back
        // like one that never answered: whatever answered on the port
        // before was stopped ahead of the instrumentation started above.
        Ok(()) => confirm_android_ready(serial, port, opts)
            .map_err(|why| take_back(serial, port, Some(&mut child), why)),
        Err(why) => Err(take_back(serial, port, Some(&mut child), why)),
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
    why: AndroidUpError,
) -> AndroidUpError {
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
    AndroidUpError::TakenBack {
        error: Box::new(why),
        back: TakenBack {
            serial: serial.to_string(),
            verdict,
            rows,
        },
    }
}

fn wait_for_health(
    child: &mut std::process::Child,
    log: &Path,
    serial: &str,
    port: u16,
    timeout_secs: u64,
) -> Result<(), AndroidUpError> {
    let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(timeout_secs));
    loop {
        let look = deadline.look();
        may_go_on(serial)?;
        // `am instrument -w` returns when the instrumentation does, so an
        // exit before /health ever answered is the runner having ended —
        // waiting out the rest of the timeout cannot change that.
        if let Ok(Some(status)) = child.try_wait() {
            return Err(AndroidUpError::Ended {
                port,
                status,
                because: instrumentation_ended_because(log),
                tail: log_tail(log),
            });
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

    Err(AndroidUpError::NotHealthy {
        secs: timeout_secs,
        because: instrumentation_ended_because(log),
        tail: log_tail(log),
    })
}

fn spawn_instrumentation(
    root: &Path,
    serial: &str,
    port: u16,
    opts: &UpOptions,
) -> Result<(std::process::Child, PathBuf), StartError> {
    let log_dir = root.join(".smix/runner");
    std::fs::create_dir_all(&log_dir).map_err(|error| StartError::LogDir {
        dir: log_dir.clone(),
        error,
    })?;
    let log = log_dir.join(format!("runner-{serial}.log"));
    let log_file = std::fs::File::create(&log).map_err(|error| StartError::Log {
        path: log.clone(),
        error,
    })?;

    // `am instrument -w` blocks for the life of the server, so it is
    // spawned rather than awaited. Its stdout is the JUnit stream; the
    // useful signal is /health, not this log.
    smix_lease::reach::may_send(serial).map_err(StartError::Spawn)?;
    let mut child =
        smix_adb::packages::instrumentation(serial, TEST_PACKAGE, TEST_RUNNER, SERVER_ENTRY)
            .stdout(Stdio::from(
                log_file.try_clone().map_err(StartError::LogHandle)?,
            ))
            .stderr(Stdio::from(log_file))
            .spawn()
            .map_err(StartError::Spawn)?;
    let pid = child.id();
    record_or_abandon(serial, port, &mut child, opts.app.clone(), &log)?;

    println!(
        "runner starting: device={serial} port={port} pid={pid} — log: {}",
        log.display()
    );
    Ok((child, log))
}

fn confirm_android_ready(serial: &str, port: u16, opts: &UpOptions) -> Result<(), AndroidUpError> {
    started_settled(
        crate::android_bring_back::settle(serial, port, opts.app.as_deref(), opts.relaunch),
        || automation_sees_an_app(port),
        &mut crate::android_bring_back::Adb { serial, port },
        serial,
        port,
    )?;
    // a screen that was not asked about counts as one that settled
    may_go_on(serial)?;
    println!("runner up: http://localhost:{port}/health = 200");
    Ok(())
}

/// What the screen under the runner this bring-up started came to, once
/// it was settled: `sees` asks the runner whether its automation sees an
/// app, and `device` is asked what it says of its screen only when it
/// does not.
pub(super) fn started_settled(
    settled: Result<(), crate::android_bring_back::Unsettled>,
    sees: impl FnOnce() -> Result<(), NoApp>,
    device: &mut impl crate::android_bring_back::Device,
    serial: &str,
    port: u16,
) -> Result<(), AndroidUpError> {
    match settled {
        // Judged below, with the device's own account of the screen.
        Ok(())
        | Err(
            crate::android_bring_back::Unsettled::Screen(_)
            | crate::android_bring_back::Unsettled::Covered(_),
        ) => {}
        Err(crate::android_bring_back::Unsettled::App(why)) => {
            return Err(AndroidUpError::App(why));
        }
    }
    if let Err(NoApp { why, in_front }) = sees() {
        return Err(AndroidUpError::NoApp {
            port,
            serial: serial.to_string(),
            why,
            screen: crate::android_screen_state::ScreenState {
                in_front,
                ..device.screen_state()
            },
        });
    }
    Ok(())
}
