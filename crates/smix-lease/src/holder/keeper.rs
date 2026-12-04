//! The watch that keeps a device declared while it is up, written down so
//! the shutdown can end it.
//!
//! A machine that names `SMIX_DEVICE_HOLD` gets a watch per booted device:
//! a shell loop under the machine's own hold command that asks `smix sim
//! list` every 30 seconds whether the device is still running. Nothing
//! remembered which process that was, so a device smix shut down kept its
//! watch for up to 30 seconds more, and the watch's last `sim list` could
//! write into a machine directory somebody had just removed. The hold
//! command may not pass a signal on to its children, so the watch runs in
//! a process group of its own and the group is what is ended.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::identify_checked;

/// What [`stop_keeper`] found and did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeeperStop {
    /// The recorded watch was alive and its group was sent TERM.
    Stopped,
    /// The record named a process that has exited or a pid now used by
    /// another process; nothing was signalled and the record is gone.
    Stale,
    /// No watch was recorded for this device.
    NoKeeper,
}

#[derive(Debug, Serialize, Deserialize)]
struct Record {
    pgid: u32,
    started: String,
}

fn path(machine: &Path, id: &str) -> PathBuf {
    machine.join("keepers").join(id)
}

/// Write down that `pid`, the leader of its own process group, watches
/// device `id`.
///
/// # Errors
///
/// The process could not be read (it is then not recorded: a record
/// without a start time could later name a stranger), or the record could
/// not be written.
pub fn record_keeper(machine: &Path, id: &str, pid: u32) -> Result<(), String> {
    let me = identify_checked(pid)
        .map_err(|e| format!("could not read process {pid}: {e}"))?
        .ok_or_else(|| format!("process {pid} exited before it was recorded"))?;
    let at = path(machine, id);
    let dir = at.parent().expect("a keeper path has a parent");
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let body = serde_json::to_vec(&Record {
        pgid: pid,
        started: me.started_at,
    })
    .map_err(|e| e.to_string())?;
    std::fs::write(&at, body).map_err(|e| format!("{}: {e}", at.display()))
}

/// End the watch recorded for device `id`, if it is still the process
/// that was recorded.
///
/// # Errors
///
/// The record could not be read or parsed, or the process table could not
/// say whether the recorded process is alive: neither is read as "it has
/// exited", and nothing is signalled.
pub fn stop_keeper(machine: &Path, id: &str) -> Result<KeeperStop, String> {
    let at = path(machine, id);
    let bytes = match std::fs::read(&at) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(KeeperStop::NoKeeper),
        Err(e) => return Err(format!("{}: {e}", at.display())),
    };
    let rec: Record = serde_json::from_slice(&bytes)
        .map_err(|e| format!("{} is not a watch record: {e}", at.display()))?;
    let live = identify_checked(rec.pgid)
        .map_err(|e| format!("could not read process {}: {e}", rec.pgid))?;
    let outcome = match live {
        Some(p) if !rec.started.is_empty() && p.started_at == rec.started => {
            let group = -i32::try_from(rec.pgid).map_err(|e| e.to_string())?;
            // SAFETY: kill(2) with a negative pid signals that process group.
            if unsafe { libc::kill(group, libc::SIGTERM) } != 0 {
                let e = std::io::Error::last_os_error();
                return Err(format!("could not end process group {}: {e}", rec.pgid));
            }
            KeeperStop::Stopped
        }
        _ => KeeperStop::Stale,
    };
    std::fs::remove_file(&at).map_err(|e| format!("{}: {e}", at.display()))?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    fn alive(pid: u32) -> bool {
        identify_checked(pid).expect("process table").is_some()
    }

    fn gone_within(pid: u32, ms: u64) -> bool {
        let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        while std::time::Instant::now() < end {
            if !alive(pid) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        !alive(pid)
    }

    /// A shell leading its own group, with a child it waits on; returns the
    /// shell and the child's pid.
    fn watch_like() -> (std::process::Child, u32) {
        let mut child = Command::new("sh")
            .args(["-c", "sleep 600 & echo $!; wait"])
            .process_group(0)
            .stdout(Stdio::piped())
            .spawn()
            .expect("sh");
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        (child, line.trim().parse().expect("sleep pid"))
    }

    #[test]
    fn a_recorded_watch_is_ended_with_its_children() {
        let dir = tempfile::tempdir().unwrap();
        let (mut sh, sleep) = watch_like();
        record_keeper(dir.path(), "dev-a", sh.id()).unwrap();
        assert_eq!(stop_keeper(dir.path(), "dev-a"), Ok(KeeperStop::Stopped));
        let _ = sh.wait();
        assert!(!alive(sh.id()), "the watch's shell is still running");
        assert!(
            gone_within(sleep, 2000),
            "the watch's child {sleep} outlived the group's TERM"
        );
        assert!(!path(dir.path(), "dev-a").exists(), "the record stayed");
    }

    #[test]
    fn a_reused_pid_is_not_signalled() {
        let dir = tempfile::tempdir().unwrap();
        let (mut sh, sleep) = watch_like();
        record_keeper(dir.path(), "dev-b", sh.id()).unwrap();
        let at = path(dir.path(), "dev-b");
        let body = format!(
            "{{\"pgid\":{},\"started\":\"Thu Jan  1 00:00:00 1970\"}}",
            sh.id()
        );
        std::fs::write(&at, body).unwrap();
        assert_eq!(stop_keeper(dir.path(), "dev-b"), Ok(KeeperStop::Stale));
        assert!(alive(sh.id()) && alive(sleep), "a stranger was signalled");
        assert!(!at.exists(), "a stale record stayed");
        let group = -i32::try_from(sh.id()).unwrap();
        // SAFETY: ends the group this test started.
        unsafe { libc::kill(group, libc::SIGKILL) };
        let _ = sh.wait();
    }

    #[test]
    fn no_record_is_no_keeper() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(stop_keeper(dir.path(), "dev-c"), Ok(KeeperStop::NoKeeper));
    }

    #[test]
    fn an_unreadable_record_is_an_error_and_signals_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let at = path(dir.path(), "dev-d");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, b"{not json").unwrap();
        let err = stop_keeper(dir.path(), "dev-d").unwrap_err();
        assert!(err.contains("not a watch record"), "{err}");
        assert!(
            at.exists(),
            "the record was removed though it was not understood"
        );
    }
}
