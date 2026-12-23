//! A synchronous adb call that ends within a time limit, its child ended
//! and reaped when it does not.
//!
//! An emulator whose console stops answering, or a device whose adbd does,
//! keeps the adb that asked it waiting for as long as it stays silent, and
//! the command that ran adb waits with it.

use std::io::Read;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// For a question only the adb server on this machine answers: `devices`,
/// `forward`. It answers in milliseconds, but the client starts the server
/// first when there is none, so this is twice what starting adb itself is
/// given.
pub const SERVER_BOUND: Duration = Duration::from_secs(30);

/// For one shell command on a device that does its work and ends: `am
/// start`, `am force-stop`, `pm list packages`, `settings put`. Android
/// restarts its own system server once that has held a call for a minute,
/// so a command still silent after one is not a slow one.
pub const DEVICE_BOUND: Duration = Duration::from_secs(60);

/// For `emu kill`. adb returns when the emulator closes its console, which
/// may be no sooner than it quits, and quitting saves a snapshot; this is
/// the minute the emulator is then given to leave adb's list.
pub const KILL_BOUND: Duration = Duration::from_secs(60);

/// For a dump whose caller goes on without it: the limit every other query
/// of the kind has, since several of them are asked in a row.
pub(crate) const READ_BOUND: Duration = smix_lease::query::QUERY_LIMIT;

/// Why a bounded call gave no output.
#[derive(Debug, thiserror::Error)]
pub enum Unfinished {
    /// The program could not be started.
    #[error("{0}")]
    NotRun(#[from] std::io::Error),
    /// It had not ended when the limit passed; it was killed and reaped.
    #[error("did not answer in {} s", after.as_secs())]
    TimedOut {
        /// The limit that passed.
        after: Duration,
    },
}

/// `cmd`'s output, or [`Unfinished::TimedOut`] once `bound` has passed.
///
/// stdout and stderr are drained on threads of their own, so a child that
/// writes more than a pipe holds is not stalled by the wait, and a process
/// the child left behind with a pipe open does not hold this call.
///
/// # Errors
///
/// The program did not start, or did not answer in time.
pub fn output_within(cmd: &mut Command, bound: Duration) -> Result<Output, Unfinished> {
    smix_lease::reach::may_run(cmd)?;
    let began = Instant::now();
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let mut pause = Duration::from_millis(1);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if began.elapsed() >= bound {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Unfinished::TimedOut { after: bound });
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    };
    let drained = |pipe: mpsc::Receiver<Vec<u8>>| {
        pipe.recv_timeout(bound.saturating_sub(began.elapsed()))
            .map_err(|_| Unfinished::TimedOut { after: bound })
    };
    Ok(Output {
        status,
        stdout: drained(stdout)?,
        stderr: drained(stderr)?,
    })
}

/// [`output_within`] for a caller that goes on without the answer: a call
/// that ran out is said on stderr, so it is not taken for one that found
/// nothing.
pub(crate) fn read_within(cmd: &mut Command, bound: Duration) -> Option<Output> {
    match output_within(cmd, bound) {
        Ok(out) => Some(out),
        Err(Unfinished::NotRun(_)) => None,
        Err(ran_out @ Unfinished::TimedOut { .. }) => {
            let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
            eprintln!(
                "warning: `adb {}` {ran_out}; going on without it",
                args.join(" ")
            );
            None
        }
    }
}

fn drain(from: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut from) = from {
            let _ = from.read_to_end(&mut bytes);
        }
        let _ = tx.send(bytes);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut c = Command::new("/bin/sh");
        c.args(["-c", script]);
        c
    }

    /// A process a test's shell left running, ended with the test.
    struct LeftBehind(u32);

    impl LeftBehind {
        fn read(wrote: &std::path::Path) -> Option<Self> {
            let pid = std::fs::read_to_string(wrote).ok()?.trim().parse().ok()?;
            Some(Self(pid))
        }
    }

    impl Drop for LeftBehind {
        fn drop(&mut self) {
            let _ = Command::new("kill").arg(self.0.to_string()).status();
        }
    }

    #[test]
    fn a_call_that_ends_in_time_gives_its_output() {
        let out = output_within(&mut sh("echo said; echo err >&2"), Duration::from_secs(10))
            .expect("it ends");
        assert_eq!(out.stdout, b"said\n");
        assert_eq!(out.stderr, b"err\n");
        assert!(out.status.success());
    }

    #[test]
    fn a_call_past_its_limit_is_ended_and_the_wait_is_the_limit() {
        let began = Instant::now();
        let ended = output_within(&mut sh("exec sleep 30"), Duration::from_millis(300));
        assert!(
            matches!(ended, Err(Unfinished::TimedOut { .. })),
            "{ended:?}"
        );
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "waited {:?}",
            began.elapsed()
        );
    }

    // red when the pipes are read to their end with no limit
    #[test]
    fn a_process_left_behind_with_the_pipe_open_does_not_hold_the_call() {
        let dir = tempfile::tempdir().expect("a temp dir is available in tests");
        let wrote = dir.path().join("pid");
        // a busy machine may not have started the shell in 300 ms: the
        // process left behind is there once its pid is written
        let left = [300, 3_000, 15_000].into_iter().find_map(|ms| {
            let bound = Duration::from_millis(ms);
            let mut adb = sh("sleep 60 & echo $! > \"$0\"");
            adb.arg(&wrote);
            let began = Instant::now();
            let ended = output_within(&mut adb, bound);
            let waited = began.elapsed();
            let left = LeftBehind::read(&wrote);
            assert!(
                matches!(ended, Err(Unfinished::TimedOut { .. })),
                "{ended:?}"
            );
            assert!(
                waited < bound + Duration::from_secs(20),
                "waited {waited:?}"
            );
            left
        });
        let left = left.expect("the shell started within 15 s");
        assert!(
            matches!(smix_lease::procinfo::parent(left.0), Ok(Some(_))),
            "nothing was left holding the pipe"
        );
    }

    #[test]
    fn a_call_that_ran_out_says_how_long_it_was_given() {
        let ran_out = Unfinished::TimedOut {
            after: SERVER_BOUND,
        };
        assert_eq!(ran_out.to_string(), "did not answer in 30 s");
    }
}
