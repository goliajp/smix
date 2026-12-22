//! Running the command over there: its output passed on here, and the
//! command stopped there when this one is stopped.

use std::process::{Command, Stdio};

use super::after::end_remote;
use super::ssh::PID_LINE;
use super::{STOPPED, Staged, said_here};

/// How ssh ended, and the lines of stdout held back for it.
pub(super) struct Relayed {
    pub(super) status: std::process::ExitStatus,
    /// With `--json`, stdout is held until ssh has ended: a connection that
    /// goes while the command there prints its object leaves part of one,
    /// and the caller reads one object, not that part and a failure after.
    pub(super) held: Vec<String>,
    /// A line of the command's stdout could not be written here: ssh and
    /// the command over there were stopped for it.
    pub(super) unwritable: Option<crate::stdout::Unwritable>,
}

/// Whether ssh ended by itself or was stopped, and not with the command's
/// own code: what the command printed may be cut off.
fn cut_off(ssh: std::process::ExitStatus) -> bool {
    use std::os::unix::process::ExitStatusExt;
    ssh.code() == Some(255) || ssh.signal().is_some()
}

impl Relayed {
    pub(super) fn cut_off(&self) -> bool {
        cut_off(self.status)
    }

    /// Print the held stdout as it came.
    pub(super) fn release(&self) {
        for line in &self.held {
            crate::put_stdout(format_args!("{line}\n"));
        }
    }

    /// Say the held stdout on stderr: the command did not finish it, and
    /// stdout carries the failure instead.
    pub(super) fn keep_on_stderr(&self) {
        if self.held.is_empty() {
            return;
        }
        eprintln!("--host: the command over there had printed this before ssh ended:");
        for line in &self.held {
            eprintln!("{line}");
        }
    }
}

/// Run `cmd`, passing its output on line by line with each staged path
/// said as the path it was given here: a caller reads `wrote shot.png`, not
/// where the file sat on the other machine. Its standard input is `ahead`
/// and then this process's own input, byte for byte.
pub(super) fn relay(
    host: &str,
    cmd: &mut Command,
    staged: &[Staged],
    ahead: Vec<u8>,
) -> std::io::Result<Relayed> {
    use std::io::{BufRead, Write};
    let swaps: Vec<(String, String)> = staged
        .iter()
        .map(|s| (s.remote.clone(), s.local.display().to_string()))
        .collect();
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(to) = child.stdin.take() {
        feed(ahead, to);
    }
    let remote_pid = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let said_pid = remote_pid.clone();
    let hold = crate::outcome::json();
    let ssh_pid = child.id();
    let ssh_gone = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let pass = |from: Box<dyn std::io::Read + Send>, to_err: bool, swaps: Vec<(String, String)>| {
        let said_pid = said_pid.clone();
        let host = host.to_owned();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for line in std::io::BufReader::new(from).lines().map_while(Result::ok) {
                if let Some(pid) = line
                    .strip_prefix(PID_LINE)
                    .and_then(|p| p.trim().parse().ok())
                {
                    said_pid.store(pid, std::sync::atomic::Ordering::SeqCst);
                    continue;
                }
                let line = said_here(&line, &swaps);
                if to_err {
                    let _ = writeln!(std::io::stderr(), "{line}");
                } else if hold {
                    held.push(line);
                } else if let Err(gone) = crate::stdout::try_put_stdout(format_args!("{line}\n")) {
                    // nothing more the command prints can reach the caller
                    stop(
                        &host,
                        said_pid.load(std::sync::atomic::Ordering::SeqCst),
                        ssh_pid,
                    );
                    return (held, Some(gone));
                }
            }
            (held, None)
        })
    };
    let out = child
        .stdout
        .take()
        .map(|o| pass(Box::new(o), false, swaps.clone()));
    let err = child.stderr.take().map(|e| pass(Box::new(e), true, swaps));
    let watch = tokio::runtime::Handle::try_current().ok().map(|rt| {
        rt.spawn(end_on_signal(
            host.to_owned(),
            remote_pid,
            (ssh_pid, ssh_gone.clone()),
        ))
    });
    let status = child.wait()?;
    ssh_gone.store(true, std::sync::atomic::Ordering::SeqCst);
    if let Some(w) = watch {
        settle(&w, status);
        w.abort();
    }
    let (mut held, mut unwritable) = (Vec::new(), None);
    let outputs = out.map(|t| (t, "stdout")).into_iter();
    for (t, which) in outputs.chain(err.map(|t| (t, "stderr"))) {
        match t.join() {
            Ok((lines, gone)) => {
                held.extend(lines);
                unwritable = unwritable.or(gone);
            }
            Err(_) => eprintln!("warning: --host: remote output for {which} was cut short"),
        }
    }
    Ok(Relayed {
        status,
        held,
        unwritable,
    })
}

/// Let `watch` say that a signal ended ssh. A terminal's Ctrl-C reaches ssh
/// and this process together, and ssh can be gone before the signal here is
/// looked at; it would then read as a connection that failed.
fn settle(watch: &tokio::task::JoinHandle<()>, ssh: std::process::ExitStatus) {
    let look = std::time::Duration::from_millis(10);
    if cut_off(ssh) {
        for _ in 0..30 {
            if STOPPED.get().is_some() {
                break;
            }
            std::thread::sleep(look);
        }
    }
    // it is stopping the command over there
    while STOPPED.get().is_some() && !watch.is_finished() {
        std::thread::sleep(look);
    }
}

/// Write `ahead` to ssh's input, then this process's own input as it
/// comes, and close it at the end of this one's. Not waited for: a command
/// over there that ends without reading its input ends ssh, and this
/// process goes on while the thread still waits on an input that stays
/// open (a terminal, a pipe nobody closes); a write after ssh has gone
/// fails and ends the thread.
fn feed(ahead: Vec<u8>, mut to: std::process::ChildStdin) {
    use std::io::Write;
    std::thread::spawn(move || {
        if to.write_all(&ahead).is_err() {
            return;
        }
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut to);
    });
}

/// Stop the command over there, when its pid was said, and the ssh this
/// process started and has not yet waited for.
fn stop(host: &str, remote: u32, ssh: u32) {
    if remote != 0
        && let Err(why) = end_remote(host, remote)
    {
        eprintln!("warning: --host: {why}");
    }
    let Ok(ssh) = i32::try_from(ssh) else {
        return;
    };
    // SAFETY: a plain kill(2) of the ssh this process started and still waits for
    unsafe {
        libc::kill(ssh, libc::SIGTERM);
    }
}

/// Stop the command over there, then ssh, when this command is stopped.
/// Without a terminal nothing tells the other end that the caller went: a
/// `sim boot --wait-ms` there went on waiting, holding its lock, for twenty
/// minutes after the caller had been stopped. The outputs are still
/// brought back and the staging removed afterwards. A caller killed
/// outright (SIGKILL) or a network that drops leaves the command running
/// until it ends by itself.
async fn end_on_signal(
    host: String,
    remote: std::sync::Arc<std::sync::atomic::AtomicU32>,
    (ssh, gone): (u32, std::sync::Arc<std::sync::atomic::AtomicBool>),
) {
    use tokio::signal::unix::{SignalKind, signal};
    let (Ok(mut term), Ok(mut int), Ok(mut hup)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
        signal(SignalKind::hangup()),
    ) else {
        return;
    };
    let code = tokio::select! {
        _ = int.recv() => 130,
        _ = term.recv() => 143,
        _ = hup.recv() => 143,
    };
    let _ = STOPPED.set(code);
    let pid = remote.load(std::sync::atomic::Ordering::SeqCst);
    if pid != 0 {
        match tokio::task::spawn_blocking(move || end_remote(&host, pid)).await {
            Ok(Ok(())) => {}
            Ok(Err(why)) => eprintln!("warning: --host: {why}"),
            Err(e) => {
                eprintln!("warning: --host: stopping pid {pid} over there did not finish: {e}")
            }
        }
    }
    if gone.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let Ok(ssh) = i32::try_from(ssh) else {
        return;
    };
    // SAFETY: a plain kill(2) of the ssh this process started and still waits for
    unsafe {
        libc::kill(ssh, libc::SIGTERM);
    }
}
