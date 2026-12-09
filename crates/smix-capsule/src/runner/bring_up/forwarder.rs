//! The port forwarder a bring-up on a phone starts.

use super::*;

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
/// Returns the child's pid, which the ledger now records so a later
/// teardown can find and stop it.
pub(super) fn spawn(
    ledger: &smix_lease::store::LeaseDir,
    root: &Path,
    udid: &str,
    port: u16,
    program: Option<&Path>,
) -> Result<u32, String> {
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
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "the port forwarder exited immediately ({status}). It is a \
                 `smix runner forward --device {udid} --device-port {port}` of its own, and its \
                 output is in {}:\n{}",
                log.display(),
                tail_for_error(&log)
            ));
        }
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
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

    if let Err(e) = record_forward_lease(ledger, udid, port, pid) {
        let why = format!("the port forwarder could not be recorded in the device ledger: {e}");
        return Err(crate::runner_rows::abandon(&mut child, &why));
    }
    println!("runner up: port forward {port} -> device (pid {pid})");
    Ok(pid)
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
