//! A log source that is a running program: each line it prints is an entry.
//!
//! An app's own log on a device is read this way — `log stream` on an iOS
//! simulator, `logcat` on an Android device — live, from the moment the
//! subscriber starts. A query of the log after the fact (`log show`) lags
//! the write by seconds, which is why a flow that asked for a line six
//! seconds after it was written was told it had never been said.

use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::watch;

use crate::MetroLogTail;
use crate::subscriber::{SubscriberHandle, parse_log_line};

/// How much of the program's standard error is kept for the warning.
const STDERR_KEPT: usize = 64 * 1024;

/// How long standard error is still read after the program exited. A
/// descendant that keeps it open must not hold the warning back, and half
/// a second covers a last write that lands after the exit status.
const STDERR_DRAIN: Duration = Duration::from_millis(500);

pub struct ProcessSubscriber;

impl ProcessSubscriber {
    /// Run `program args…` and push each line of its standard output into
    /// `tail`. The program runs until it exits or the handle is shut down
    /// or dropped; shutting it down kills it and waits for it. A program
    /// that cannot start, whose output cannot be read, or that ends in
    /// failure before it is shut down says so on standard error, with what
    /// the program said there.
    pub fn start(program: String, args: Vec<String>, tail: MetroLogTail) -> SubscriberHandle {
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let join = tokio::spawn(pump(program, args, tail, shutdown_rx, |said: String| {
            eprintln!("WARN: {said}")
        }));
        SubscriberHandle::new(shutdown_tx, join)
    }
}

fn command(program: &str, args: &[String]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd
}

/// Feed `tail` from the program until it ends or `shutdown` fires; every
/// warning leaves through `say`.
async fn pump(
    program: String,
    args: Vec<String>,
    tail: MetroLogTail,
    mut shutdown: watch::Receiver<bool>,
    mut say: impl FnMut(String) + Send + 'static,
) {
    let mut child = match command(&program, &args).spawn() {
        Ok(c) => c,
        Err(e) => return say(format!("log source `{program}` did not start: {e}")),
    };
    // both are piped by `command`, so both are there
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        return;
    };
    let label = format!("{program} {}", args.join(" "));
    drain(&label, &mut child, out, err, &tail, &mut shutdown, &mut say).await;
}

/// What the program said on standard error, kept up to `STDERR_KEPT`.
#[derive(Default)]
struct Stderr {
    kept: Vec<u8>,
    cut: bool,
    open: bool,
    broke: Option<std::io::Error>,
}

impl Stderr {
    fn keep(&mut self, bytes: &[u8]) {
        let room = STDERR_KEPT.saturating_sub(self.kept.len());
        self.kept.extend_from_slice(&bytes[..bytes.len().min(room)]);
        self.cut |= bytes.len() > room;
    }

    fn words(&self) -> String {
        let mut words = String::from_utf8_lossy(&self.kept).trim().to_string();
        if let Some(e) = &self.broke {
            words.push_str(&format!(" (stderr could not be read further: {e})"));
        }
        if self.cut || self.open {
            words.push_str(" (stderr cut short)");
        }
        words
    }
}

fn push_line(buf: &mut Vec<u8>, tail: &MetroLogTail) {
    let line = String::from_utf8_lossy(buf);
    let (level, message) = parse_log_line(&line);
    if !message.is_empty() {
        tail.push(level, message);
    }
    buf.clear();
}

/// The loop over the program's two pipes, its exit and the shutdown. It
/// owns every buffer, so no read is lost when another arm wins; standard
/// output is read until it closes or the run stops, whatever the program's
/// status, and standard error until it closes or `STDERR_DRAIN` after the
/// exit. The readers are generic so a test can stand in a pipe that fails,
/// which a real pipe cannot be made to do on demand.
async fn drain<O, E>(
    label: &str,
    child: &mut Child,
    out: O,
    mut err: E,
    tail: &MetroLogTail,
    shutdown: &mut watch::Receiver<bool>,
    say: &mut impl FnMut(String),
) where
    O: AsyncRead + Unpin,
    E: AsyncRead + Unpin,
{
    let mut out = BufReader::new(out);
    let mut line = Vec::new();
    let mut out_open = true;
    let mut stderr = Stderr {
        open: true,
        ..Stderr::default()
    };
    let mut scratch = [0u8; 8192];
    let mut status: Option<ExitStatus> = None;
    let mut said = false;
    let deadline = tokio::time::sleep(Duration::MAX);
    tokio::pin!(deadline);
    let mut deadline_passed = false;
    loop {
        if let Some(s) = status
            && !s.success()
            && !said
            && (!stderr.open || deadline_passed)
        {
            said = true;
            say(format!(
                "log source `{label}` ended ({s}), so `expect: signal` reads no line it \
                 printed after: {}",
                stderr.words()
            ));
        }
        if status.is_some() && !out_open && (!stderr.open || deadline_passed) {
            return;
        }
        tokio::select! {
            read = out.read_until(b'\n', &mut line), if out_open => match read {
                Ok(0) => {
                    if !line.is_empty() {
                        push_line(&mut line, tail);
                    }
                    out_open = false;
                }
                Ok(_) => push_line(&mut line, tail),
                Err(e) => {
                    let _ = child.start_kill();
                    let _ = child.wait().await;
                    return say(format!(
                        "log source `{label}` was ended: its output could not be read ({e}), \
                         so no later line of it reaches `expect: signal`"
                    ));
                }
            },
            read = err.read(&mut scratch), if stderr.open && !deadline_passed => match read {
                Ok(0) => stderr.open = false,
                Ok(n) => stderr.keep(&scratch[..n]),
                Err(e) => {
                    stderr.broke = Some(e);
                    stderr.open = false;
                }
            },
            waited = child.wait(), if status.is_none() => match waited {
                Ok(s) => {
                    status = Some(s);
                    deadline
                        .as_mut()
                        .reset(tokio::time::Instant::now() + STDERR_DRAIN);
                }
                // a child this loop spawned and still holds is always
                // waitable; the arm is here because wait returns a Result
                Err(e) => {
                    let _ = child.start_kill();
                    return say(format!("log source `{label}` could not be waited for: {e}"));
                }
            },
            () = &mut deadline, if status.is_some() && !deadline_passed => deadline_passed = true,
            _ = shutdown.changed() => {
                let _ = child.start_kill();
                let _ = child.wait().await;
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
