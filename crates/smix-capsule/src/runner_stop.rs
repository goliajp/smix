//! Stopping an `xcodebuild` session this crate started, and reading back
//! that it is gone.

use std::time::Duration;

/// Whether `pid` is still a running process. A zombie is not: it has
/// exited and only waits for a parent to reap it, which a long-lived
/// host such as the MCP server may never do for a child it let go of.
/// `Err` when the process table could not say.
pub(crate) fn running(pid: u32) -> Result<bool, String> {
    smix_lease::procinfo::facts(pid)
        .map(|f| f.is_some_and(|f| smix_lease::store::is_running(&f)))
        .map_err(|e| format!("cannot tell whether pid {pid} is still running: {e}"))
}

fn gone_within(
    pid: u32,
    limit: Duration,
    running: &impl Fn(u32) -> Result<bool, String>,
) -> Result<bool, String> {
    let deadline = smix_adb::wait::Deadline::after(limit);
    loop {
        let look = deadline.look();
        if !running(pid)? {
            return Ok(true);
        }
        if deadline.passed_by(look) {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Interrupt `pid`, give it `grace` to wind down, kill it if it has not,
/// and return only once it is no longer running.
///
/// The caller drops its record of the session after this returns, so an
/// `Ok` must mean the process is gone: a record dropped while the process
/// lives leaves a runner nobody can find to stop.
pub(crate) fn stop(pid: u32, grace: Duration) -> Result<(), String> {
    stop_with(pid, grace, &running, &mut crate::runner::signal)
}

/// [`stop`], with the process table and the signal handed in. A pid
/// whose state cannot be read is never escalated to SIGKILL: what is at
/// that pid is unknown.
fn stop_with(
    pid: u32,
    grace: Duration,
    running: &impl Fn(u32) -> Result<bool, String>,
    signal: &mut impl FnMut(u32, &str) -> Result<(), String>,
) -> Result<(), String> {
    // a SIGINT that never arrived is not a session ignoring it, and what
    // refused it would refuse SIGKILL too
    if let Err(e) = signal(pid, "-INT") {
        return if running(pid)? { Err(e) } else { Ok(()) };
    }
    if gone_within(pid, grace, running)? {
        return Ok(());
    }
    // xcodebuild answers an interrupt by collecting simulator diagnostics
    // first, which on a loaded machine can run for its own ten-minute limit.
    eprintln!(
        "warning: pid {pid} still running {}s after SIGINT — escalating to \
         SIGKILL (expect a macOS crash-report dialog from the runner app)",
        grace.as_secs()
    );
    signal(pid, "-9")?;
    if gone_within(pid, Duration::from_secs(5), running)? {
        return Ok(());
    }
    Err(format!(
        "pid {pid} is still running after SIGINT and SIGKILL — inspect \
         `ps -o pid,stat,command -p {pid}`"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_ignores_the_interrupt_is_gone_when_stop_returns() {
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", "trap '' INT; exec sleep 30"])
            .spawn()
            .unwrap();
        let pid = child.id();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            running(pid),
            Ok(true),
            "the subject must be running before the stop"
        );

        stop(pid, Duration::from_millis(500)).unwrap();

        assert_eq!(
            running(pid),
            Ok(false),
            "pid {pid} still running after stop returned Ok"
        );
        child.wait().unwrap();
    }

    #[test]
    fn an_exited_child_nobody_reaped_is_not_running() {
        let child = std::process::Command::new("/bin/sh")
            .args(["-c", "exit 0"])
            .spawn()
            .unwrap();
        let pid = child.id();
        std::thread::sleep(Duration::from_millis(300));
        let stat = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        assert!(
            String::from_utf8_lossy(&stat.stdout)
                .trim()
                .starts_with('Z'),
            "the subject must be an unreaped zombie for this to test anything"
        );

        assert_eq!(running(pid), Ok(false));
        drop(child);
    }
    #[test]
    fn a_pid_whose_state_cannot_be_read_is_a_failed_stop_and_never_killed() {
        let mut sent: Vec<String> = Vec::new();
        let unreadable = |_: u32| Err("the process table did not answer".to_string());
        let stopped = stop_with(
            4242,
            Duration::from_millis(300),
            &unreadable,
            &mut |_, sig| {
                sent.push(sig.to_string());
                Ok(())
            },
        );
        assert!(
            stopped
                .as_ref()
                .is_err_and(|e| e.contains("did not answer")),
            "expected a failed stop, got {stopped:?}"
        );
        assert_eq!(sent, vec!["-INT"], "nothing past the interrupt is sent");
    }
}
