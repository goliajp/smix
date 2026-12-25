//! Stopping an `xcodebuild` session this crate started, and reading back
//! that it is gone.

use crate::holder_gate::DownError;
use smix_lease::ProcIdentity;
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

pub(crate) fn running_recorded(proc: &ProcIdentity) -> Result<bool, String> {
    smix_lease::holder::probe_checked(proc)
        .map(|probe| probe.identity_matches)
        .map_err(|e| {
            format!(
                "cannot verify the recorded process at pid {}: {e}",
                proc.pid
            )
        })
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
    stop_with(pid, grace, &running, &mut crate::runner::signal, &|| Ok(()))
        .map(|_| ())
        .map_err(String::from)
}

/// Stop the recorded process. Return its start time only if SIGINT was sent.
pub(crate) fn stop_guarded(
    proc: &ProcIdentity,
    grace: Duration,
    authorize: &impl Fn() -> Result<(), DownError>,
) -> Result<Option<i64>, DownError> {
    let read_start = || {
        smix_lease::procinfo::started(proc.pid)
            .map_err(|e| format!("cannot read the start of runner pid {}: {e}", proc.pid))
    };
    let Some(started) = read_start()? else {
        return Ok(None);
    };
    let signalled = stop_with(
        proc.pid,
        grace,
        &|_| Ok(running_recorded(proc)? && read_start()? == Some(started)),
        &mut crate::runner::signal,
        authorize,
    )?;
    Ok(signalled.then_some(started))
}

/// [`stop`] for the runner a bring-up started and recorded. The caller
/// keeps the ledger row of a runner that did not stop and returns the
/// failure, so the failure names what stays: device, port and pid.
pub(crate) fn stop_recorded(udid: &str, port: u16, pid: u32) -> Result<(), String> {
    stop(pid, Duration::from_secs(30)).map_err(|why| left_running(udid, port, pid, &why))
}

/// The failed stop `why` of a recorded runner, with what it leaves.
fn left_running(udid: &str, port: u16, pid: u32, why: &str) -> String {
    format!(
        "{why}\nLeft on {udid}: the runner behind port {port}, recorded as pid {pid}. The \
         ledger row is kept; `smix runner down --device {udid}` finishes it."
    )
}

/// [`stop`], with the process table and the signal handed in. A pid
/// whose state cannot be read is never escalated to SIGKILL: what is at
/// that pid is unknown.
fn stop_with(
    pid: u32,
    grace: Duration,
    running: &impl Fn(u32) -> Result<bool, String>,
    signal: &mut impl FnMut(u32, &str) -> Result<(), String>,
    authorize: &impl Fn() -> Result<(), DownError>,
) -> Result<bool, DownError> {
    authorize()?;
    if !running(pid)? {
        return Ok(false);
    }
    // a SIGINT that never arrived is not a session ignoring it, and what
    // refused it would refuse SIGKILL too
    if let Err(e) = signal(pid, "-INT") {
        return if running(pid)? {
            Err(e.into())
        } else {
            Ok(false)
        };
    }
    if gone_within(pid, grace, running)? {
        return Ok(true);
    }
    authorize()?;
    if !running(pid)? {
        return Ok(true);
    }
    let killed = signal(pid, "-9");
    // xcodebuild answers an interrupt by collecting simulator diagnostics
    // first, which on a loaded machine can run for its own ten-minute limit.
    eprintln!(
        "warning: pid {pid} still running {}s after SIGINT — escalating to \
         SIGKILL (expect a macOS crash-report dialog from the runner app)",
        grace.as_secs()
    );
    if let Err(e) = killed {
        return if running(pid)? {
            Err(e.into())
        } else {
            Ok(true)
        };
    }
    if gone_within(pid, Duration::from_secs(5), running)? {
        return Ok(true);
    }
    Err(format!(
        "pid {pid} is still running after SIGINT and SIGKILL — inspect \
         `ps -o pid,stat,command -p {pid}`"
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_ignores_the_interrupt_is_gone_when_stop_returns() {
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", "trap '' INT; echo deaf; exec sleep 30"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id();
        // an interrupt sent before the trap is set would end it
        let mut said = String::new();
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(child.stdout.take().unwrap()),
            &mut said,
        )
        .unwrap();
        assert_eq!(said, "deaf\n");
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
        let ended = std::os::unix::process::ExitStatusExt::signal(&child.wait().unwrap());
        assert_eq!(ended, Some(9), "the interrupt was not ignored");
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
    /// A stop the system refuses, of a process that is running: the pid
    /// of this test, which the signal handed in never reaches.
    #[test]
    fn a_recorded_runner_that_did_not_stop_is_named_by_device_port_and_pid() {
        let pid = std::process::id();
        let refused = stop_with(
            pid,
            Duration::from_millis(300),
            &|_| Ok(true),
            &mut |_, _| Err("kill: operation not permitted".to_string()),
            &|| Ok(()),
        )
        .map_err(|why| left_running("0A0A0A0A-MADE-UP", 22195, pid, &why.to_string()))
        .expect_err("a refused signal to a running process is a failed stop");
        assert!(refused.contains("operation not permitted"), "{refused}");
        assert!(
            refused.contains(&format!(
                "Left on 0A0A0A0A-MADE-UP: the runner behind port 22195, recorded as pid {pid}"
            )),
            "{refused}"
        );
        assert!(
            refused.contains("smix runner down --device 0A0A0A0A-MADE-UP"),
            "{refused}"
        );
    }

    #[test]
    fn a_pid_whose_state_cannot_be_read_is_a_failed_stop_and_never_killed() {
        let mut sent: Vec<String> = Vec::new();
        let checked = std::cell::Cell::new(false);
        let unreadable = |_: u32| {
            if checked.replace(true) {
                return Err("the process table did not answer".to_string());
            }
            Ok(true)
        };
        let stopped = stop_with(
            4242,
            Duration::from_millis(300),
            &unreadable,
            &mut |_, sig| {
                sent.push(sig.to_string());
                Ok(())
            },
            &|| Ok(()),
        );
        assert!(
            stopped
                .as_ref()
                .is_err_and(|e| e.to_string().contains("did not answer")),
            "expected a failed stop, got {stopped:?}"
        );
        assert_eq!(sent, vec!["-INT"], "nothing past the interrupt is sent");
    }

    #[test]
    fn a_holder_that_appears_during_the_wait_prevents_escalation() {
        let held = std::cell::Cell::new(false);
        let mut sent = Vec::new();
        let result = stop_with(
            4242,
            Duration::ZERO,
            &|_| Ok(true),
            &mut |_, signal| {
                sent.push(signal.to_string());
                held.set(true);
                Ok(())
            },
            &|| {
                if held.get() {
                    return Err(DownError::refused(None, "a new holder acquired the device"));
                }
                Ok(())
            },
        );
        assert_eq!(sent, ["-INT"]);
        assert_eq!(
            result,
            Err(DownError::refused(None, "a new holder acquired the device"))
        );
    }

    #[test]
    fn a_reused_runner_pid_never_receives_the_next_signal() {
        for (replace_at, expected_signals) in [(1, &[][..]), (2, &["-INT"][..])] {
            let checks = std::cell::Cell::new(0);
            let mut sent = Vec::new();
            let acted = stop_with(
                4242,
                Duration::ZERO,
                &|_| Ok(checks.get() < replace_at),
                &mut |_, signal| {
                    sent.push(signal.to_string());
                    Ok(())
                },
                &|| {
                    checks.set(checks.get() + 1);
                    Ok(())
                },
            )
            .expect("the runner at the recorded identity is gone");
            assert_eq!(checks.get(), replace_at);
            assert_eq!(sent.as_slice(), expected_signals);
            assert_eq!(acted, !expected_signals.is_empty());
        }
    }

    #[test]
    fn an_existing_pid_with_a_different_start_time_is_already_gone() {
        let mut recorded = smix_lease::holder::identify_checked(std::process::id())
            .expect("read this process")
            .expect("this process is running");
        assert_eq!(running_recorded(&recorded), Ok(true));
        recorded.started_at.push_str(" (previous process)");
        assert_eq!(running_recorded(&recorded), Ok(false));
    }
}
