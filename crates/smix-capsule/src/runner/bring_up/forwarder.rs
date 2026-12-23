//! The port forwarder a bring-up on a phone starts, and what becomes of
//! it when the runner does not come up.

use super::*;
use crate::runner_rows::{RowKind, gives_way};
use smix_lease::{ProcIdentity, Resource};

/// A forwarder this bring-up started, as the ledger records it.
pub(super) struct Started {
    child: std::process::Child,
    proc: ProcIdentity,
    port: u16,
}

impl Started {
    /// End it and drop the row that names it. By the handle: it is this
    /// process's child, and reaping it is what takes its pid out of the
    /// process table.
    fn stop(mut self, ledger: &smix_lease::store::LeaseDir, udid: &str) -> Result<String, String> {
        let (pid, port) = (self.proc.pid, self.port);
        self.child
            .kill()
            .and_then(|()| self.child.wait())
            .map_err(|e| {
                format!(
                    "the port forward on {port} this bring-up started (pid {pid}) could not \
                     be stopped: {e}; its ledger row is kept, so `smix runner down --device \
                     {udid}` finds it"
                )
            })?;
        drop_row(ledger, udid, &self.proc).map_err(|e| {
            format!(
                "the port forward on {port} this bring-up started (pid {pid}) was stopped, \
                 but its ledger row was not dropped: {e}"
            )
        })?;
        Ok(format!(
            "runner up: stopped the port forward on {port} this bring-up started (pid {pid})"
        ))
    }
}

/// Drop the forward row that names `started`, and no later one.
fn drop_row(
    ledger: &smix_lease::store::LeaseDir,
    udid: &str,
    started: &ProcIdentity,
) -> Result<(), smix_lease::store::LeaseError> {
    smix_lease::store::retain_resources(
        ledger,
        udid,
        |r| !matches!(r, Resource::PortForward { proc, .. } if proc == started),
    )
}

/// How the attempt ended, once the forwarder it started is stopped unless
/// the runner is up.
///
/// The forwarder is its own process so that it outlives a `runner up`
/// that worked. Nothing else ends it after one that did not: the command
/// returns, and the forwarder stays on the port with no runner behind it.
/// Only the one this attempt started is stopped.
pub(super) fn unless_up(
    ledger: &smix_lease::store::LeaseDir,
    udid: &str,
    started: Option<Started>,
    attempt: Result<Attempt, AttemptError>,
) -> Result<Attempt, AttemptError> {
    let Some(started) = started else {
        return attempt;
    };
    match attempt {
        Ok(up @ Attempt::Up { .. }) => Ok(up),
        Ok(timed_out @ Attempt::TimedOut { .. }) => {
            let said = started
                .stop(ledger, udid)
                .map_err(AttemptError::Forwarder)?;
            println!("{said}");
            Ok(timed_out)
        }
        Err(why) => Err(AttemptError::ForwarderAfter {
            attempt: Box::new(why),
            forwarder: started.stop(ledger, udid),
        }),
    }
}

/// The forwarder's command: `program`, or this executable when none is
/// given, run as `runner forward` for one device and port.
fn command(program: Option<&Path>, udid: &str, port: u16) -> Result<std::process::Command, String> {
    let program = match program {
        Some(program) => program.to_path_buf(),
        None => std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?,
    };
    let mut cmd = std::process::Command::new(program);
    cmd.arg("runner")
        .arg("forward")
        .arg("--device")
        .arg(udid)
        .arg("--device-port")
        .arg(port.to_string());
    Ok(cmd)
}

/// Spawn a process whose only job is to hold a port forwarder open.
///
/// The forwarder is a listener living inside a process, and `runner up`
/// exits as soon as the runner is healthy — so a forwarder started here
/// would die seconds later, taking the only route to the device's runner
/// with it. Same shape as the supervisor sidecar, and for the same
/// reason: what must outlive the command has to be its own process.
///
/// Returns the forwarder as the ledger now records it, so this bring-up
/// can stop it and a later teardown can find it.
pub(super) fn spawn(
    ledger: &smix_lease::store::LeaseDir,
    root: &Path,
    udid: &str,
    port: u16,
    program: Option<&Path>,
) -> Result<Started, String> {
    if let Some(why) = already_forwarded(ledger, udid)? {
        return Err(why);
    }
    // asked before the forwarder exists: afterwards an answer on the port
    // cannot be told from the forwarder's own
    if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
        return Err(held_by_another(udid, port));
    }
    let runner_dir = root.join(".smix/runner");
    std::fs::create_dir_all(&runner_dir).map_err(|e| format!("mkdir .smix/runner: {e}"))?;
    let log = runner_dir.join(format!("forward-{udid}.log"));
    let log_file =
        std::fs::File::create(&log).map_err(|e| format!("create {}: {e}", log.display()))?;
    let log_err = log_file
        .try_clone()
        .map_err(|e| format!("clone forward log handle: {e}"))?;

    let mut cmd = command(program, udid, port)?;
    cmd.stdin(std::process::Stdio::null())
        .stdout(log_file)
        .stderr(log_err);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group: a Ctrl-C in the terminal that ran
        // `runner up` should not take the forwarder with it, any more
        // than it takes the runner.
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| format!("spawn forwarder: {e}"))?;
    let pid = child.id();

    // Wait for the port to answer, and treat not answering as a failure.
    //
    // This used to wait and then report success either way, which is
    // worse than not waiting at all: on 2026-08-06 the forwarder died
    // immediately — it could not resolve the device it was handed — and
    // `runner up` printed `port forward 22097 -> device (pid 30199)`
    // about a process that was already gone, wrote a ledger row for it,
    // and let xcodebuild run for two minutes against a pipe that never
    // existed. A check that cannot fail is decoration.
    let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(10));
    let mut ready = false;
    loop {
        let look = deadline.look();
        // the port first, then the forwarder: one that has exited did not
        // give the answer just heard
        let answered = std::net::TcpStream::connect(("127.0.0.1", port)).is_ok();
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "the port forwarder exited immediately ({status}). It is a \
                 `smix runner forward --device {udid} --device-port {port}` of its own, and its \
                 output is in {}:\n{}",
                log.display(),
                tail_for_error(&log)
            ));
        }
        if answered {
            ready = true;
            break;
        }
        if deadline.passed_by(look) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if !ready {
        let killed = child.kill().err().map_or_else(String::new, |e| {
            format!("\nand the forwarder pid {pid} could not be killed: {e}")
        });
        return Err(format!(
            "the port forwarder never accepted a connection on {port} within 10s. \
             Its output is in {}:\n{}{killed}",
            log.display(),
            tail_for_error(&log)
        ));
    }

    let proc = match record_forward_lease(ledger, udid, port, pid) {
        Ok(proc) => proc,
        Err(e) => {
            let why = format!("the port forwarder could not be recorded in the device ledger: {e}");
            return Err(crate::runner_rows::abandon(&mut child, &why));
        }
    };
    let take_back =
        || drop_row(ledger, udid, &proc).map_err(|e| format!("its row is still there: {e}"));
    if let Some(why) = gives_way(
        ledger,
        port,
        udid,
        RowKind::PortForward,
        &mut child,
        take_back,
    ) {
        return Err(why);
    }
    println!("runner up: port forward {port} -> device (pid {pid})");
    Ok(Started { child, proc, port })
}

/// The refusal for a device whose ledger already records a port forward
/// that is still running.
///
/// A second forwarder cannot bind a port the first one holds, and the
/// wait for "the port answers" is satisfied by the first: the bring-up
/// went on through somebody else's pipe, and the ledger's one row was
/// rewritten to name a process that had already failed to bind. On
/// another port the row is rewritten just the same. Stopping the first
/// here would cut the route of a runner that may be in use, so it is
/// named and left to `runner down`, which asks who holds the device.
fn already_forwarded(
    ledger: &smix_lease::store::LeaseDir,
    udid: &str,
) -> Result<Option<String>, String> {
    let Some((on, proc)) = crate::runner_rows::recorded_forward(ledger, udid)? else {
        return Ok(None);
    };
    let probe = smix_lease::holder::probe_checked(&proc).map_err(|e| {
        format!(
            "a port forward is recorded for {udid} on port {on} (pid {}), and whether it \
             is still running could not be read: {e}",
            proc.pid
        )
    })?;
    if !(probe.pid_exists && probe.identity_matches) {
        return Ok(None);
    }
    Ok(Some(format!(
        "a port forward for {udid} is already recorded and running: pid {} on port {on} \
         ({}). A device's ledger names one forward, and starting a second would leave \
         this one running with no record.\n\
         `smix runner down --device {udid}` stops it, and the runner it leads to; then run \
         this again.",
        proc.pid, proc.cmd
    )))
}

/// The refusal for a port that takes connections before this bring-up
/// has started a forwarder on it.
///
/// The forwarder could not bind it, and the wait for "the port answers"
/// would be satisfied by whoever holds it: the build would go on through
/// a listener no ledger records.
fn held_by_another(udid: &str, port: u16) -> String {
    format!(
        "port {port} already takes connections, and the ledger records no running port \
         forward for {udid}: another process holds it, so a forwarder started now could not \
         bind it and the runner would be asked for through a listener that is not its \
         forward. `lsof -nP -iTCP:{port} -sTCP:LISTEN` names the process; stop it, or bring \
         the runner up on another port with --runner-port."
    )
}

/// Last few lines of a log, for putting inside an error message.
///
/// The forwarder's own failure is written there and nowhere else; an
/// error that names a path a person then has to go and open is a worse
/// error than one that quotes it.
fn tail_for_error(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return "  (its log could not be read)".to_string();
    };
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with("kevy:") && !l.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(5);
    lines[start..]
        .iter()
        .map(|l| format!("  {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}
