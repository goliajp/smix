//! A synchronous adb call that ends within a time limit, its child ended
//! and reaped when it does not.

use std::io::Read;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Why a bounded call gave no output.
#[derive(Debug)]
pub(crate) enum Unfinished {
    /// The program could not be started.
    NotRun(std::io::Error),
    /// It had not ended when the limit passed; it was killed and reaped.
    TimedOut,
}

/// `cmd`'s output, or [`Unfinished::TimedOut`] once `bound` has passed.
///
/// stdout and stderr are drained on threads of their own, so a child that
/// writes more than a pipe holds is not stalled by the wait.
pub(crate) fn output_within(mut cmd: Command, bound: Duration) -> Result<Output, Unfinished> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(Unfinished::NotRun)?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let began = Instant::now();
    let mut pause = Duration::from_millis(1);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(Unfinished::NotRun)? {
            break status;
        }
        if began.elapsed() >= bound {
            // the readers are left to end with the pipes; a grandchild that
            // kept one open must not hold this call past its limit
            let _ = child.kill();
            let _ = child.wait();
            return Err(Unfinished::TimedOut);
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    };
    Ok(Output {
        status,
        stdout: stdout.join().expect("a pipe reader does not panic"),
        stderr: stderr.join().expect("a pipe reader does not panic"),
    })
}

fn drain(from: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut from) = from {
            let _ = from.read_to_end(&mut bytes);
        }
        bytes
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut c = Command::new("/bin/sh");
        c.args(["-c", script]);
        c
    }

    #[test]
    fn a_call_that_ends_in_time_gives_its_output() {
        let out =
            output_within(sh("echo said; echo err >&2"), Duration::from_secs(10)).expect("it ends");
        assert_eq!(out.stdout, b"said\n");
        assert_eq!(out.stderr, b"err\n");
        assert!(out.status.success());
    }

    #[test]
    fn a_call_past_its_limit_is_ended_and_the_wait_is_the_limit() {
        let began = Instant::now();
        let ended = output_within(sh("exec sleep 30"), Duration::from_millis(300));
        assert!(matches!(ended, Err(Unfinished::TimedOut)), "{ended:?}");
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "waited {:?}",
            began.elapsed()
        );
    }
}
