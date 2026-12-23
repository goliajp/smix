//! Ending one recorded process and the processes below it: SIGTERM, then
//! SIGKILL. A pid that is another process by now is never signalled.

use crate::ProcIdentity;
use crate::holder;
use std::time::{Duration, Instant};

/// How long a process is given after SIGTERM, and again after SIGKILL.
const TERM_WAIT: Duration = Duration::from_secs(10);
const KILL_WAIT: Duration = Duration::from_secs(5);

/// Whether `proc` is still the process recorded.
///
/// # Errors
///
/// The process table was not read, in a sentence.
pub fn still_there(proc: &ProcIdentity) -> Result<bool, String> {
    holder::probe_checked(proc)
        .map(|p| p.pid_exists && p.identity_matches)
        .map_err(|e| format!("The process table could not be read ({e})."))
}

fn gone_within(procs: &[ProcIdentity], limit: Duration) -> Result<bool, String> {
    let until = Instant::now() + limit;
    loop {
        let mut left = false;
        for proc in procs {
            left |= still_there(proc)?;
        }
        if !left {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Send `signal` to each of `procs` that is still the process recorded.
fn signal_each(procs: &[ProcIdentity], signal: libc::c_int) -> Result<(), String> {
    for proc in procs {
        let Ok(pid) = libc::pid_t::try_from(proc.pid) else {
            continue;
        };
        if still_there(proc)? {
            // SAFETY: a plain kill(2) of one pid whose start time was just read
            unsafe {
                libc::kill(pid, signal);
            }
        }
    }
    Ok(())
}

/// Every process below `pid`, read before anything is signalled: once the
/// parent is gone they no longer name it.
fn below(pid: u32) -> Vec<ProcIdentity> {
    let table = crate::procinfo::list();
    let mut found = vec![pid];
    let mut at = 0;
    while at < found.len() {
        let parent = found[at];
        found.extend(
            table
                .iter()
                .filter(|row| row.ppid == parent && !found.contains(&row.pid))
                .map(|row| row.pid)
                .collect::<Vec<_>>(),
        );
        at += 1;
    }
    found
        .into_iter()
        .skip(1)
        .filter_map(|pid| holder::identify_checked(pid).ok().flatten())
        .collect()
}

/// End `proc` and the processes below it: SIGTERM, then SIGKILL for what
/// is left. Says which signal the process itself went on.
///
/// # Errors
///
/// It is still running after both, or the process table was not read.
pub fn end(proc: &ProcIdentity) -> Result<&'static str, String> {
    let children = below(proc.pid);
    let own = std::slice::from_ref(proc);
    signal_each(own, libc::SIGTERM)?;
    let signal = if gone_within(own, TERM_WAIT)? {
        "SIGTERM"
    } else {
        signal_each(own, libc::SIGKILL)?;
        if !gone_within(own, KILL_WAIT)? {
            return Err(format!(
                "pid {} is still running after SIGTERM and SIGKILL.",
                proc.pid
            ));
        }
        "SIGKILL"
    };
    signal_each(&children, libc::SIGTERM)?;
    if !gone_within(&children, KILL_WAIT)? {
        signal_each(&children, libc::SIGKILL)?;
    }
    Ok(signal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    fn identity(child: &Child) -> ProcIdentity {
        holder::identify_checked(child.id())
            .expect("the process table answers")
            .expect("the child is running")
    }

    fn children_of(pid: u32) -> Vec<ProcIdentity> {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let found = below(pid);
            if !found.is_empty() || Instant::now() >= until {
                return found;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn a_process_that_ignores_sigterm_is_killed_with_its_child_and_nobody_else() {
        // the child inherits the ignored SIGTERM
        let mut deaf = Command::new("/bin/sh")
            .args(["-c", "trap '' TERM; sleep 300 & wait"])
            .spawn()
            .expect("sh runs");
        let mut bystander = Command::new("sleep")
            .arg("300")
            .spawn()
            .expect("sleep runs");
        let own = identity(&deaf);
        let children = children_of(own.pid);
        assert_eq!(children.len(), 1, "{children:?}");
        assert!(children[0].cmd.contains("sleep 300"), "{children:?}");

        let signal = end(&own);
        // the child's SIGKILL was sent last and is not waited for
        let children_gone = gone_within(&children, Duration::from_secs(5));
        let left: Vec<bool> = std::iter::once(&own)
            .chain(&children)
            .map(|p| still_there(p).expect("the process table answers"))
            .collect();
        let bystander_runs = bystander.try_wait().expect("our child").is_none();
        let _ = bystander.kill();
        let _ = bystander.wait();
        let _ = deaf.wait();
        assert_eq!(signal, Ok("SIGKILL"));
        assert_eq!(children_gone, Ok(true), "the child outlived the process");
        assert_eq!(left, [false, false], "the process, then its child");
        assert!(bystander_runs, "a process that was not below it was ended");
    }

    #[test]
    fn a_process_that_heeds_sigterm_is_not_killed() {
        let mut heeds = Command::new("sleep")
            .arg("300")
            .spawn()
            .expect("sleep runs");
        let own = identity(&heeds);
        let signal = end(&own);
        let status = heeds.wait().expect("our child");
        assert_eq!(signal, Ok("SIGTERM"));
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&status),
            Some(libc::SIGTERM)
        );
    }

    #[test]
    fn a_pid_whose_start_differs_from_the_record_is_never_signalled() {
        let mut other = Command::new("sleep")
            .arg("300")
            .spawn()
            .expect("sleep runs");
        let mut recorded = identity(&other);
        recorded.started_at = "Thu Jan  1 00:00:00 2026".into();
        signal_each(std::slice::from_ref(&recorded), libc::SIGKILL)
            .expect("the process table answers");
        std::thread::sleep(Duration::from_millis(300));
        let runs = other.try_wait().expect("our child").is_none();
        let _ = other.kill();
        let _ = other.wait();
        assert!(runs, "a reused pid was signalled");
    }
}
