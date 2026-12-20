//! This process's own standard input as a log source.
//!
//! An input is read once: what one subscriber was handed, the next cannot
//! read again, and a read in progress cannot be called off. So one thread
//! reads it for as long as the process lives, whoever is listening, and
//! puts whole lines in a queue a subscriber drains. A line that comes
//! between two subscribers waits there for the next.
//!
//! A child process that is given no input of its own gets this process's:
//! an `adb shell` started while a flow runs reads whatever is in the pipe.
//! So the input is taken first, and what children inherit after that is
//! empty.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, IsTerminal};
use std::os::fd::{AsFd, AsRawFd};
use std::sync::{Mutex, Once, OnceLock, PoisonError};

use tokio::sync::{Notify, watch};

use crate::MetroLogTail;
use crate::subscriber::{FileTailSubscriber, SubscriberHandle, parse_log_line};

static LINES: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static ARRIVED: Notify = Notify::const_new();
static READER: Once = Once::new();
static TAKEN: OnceLock<std::io::Result<File>> = OnceLock::new();

pub struct StdinSubscriber;

/// Take this process's standard input for [`StdinSubscriber`], leaving an
/// empty one in its place: from here on no child process reads a line of
/// it. Called before the first child is started; again, it does nothing.
pub fn take() {
    TAKEN.get_or_init(|| {
        let input = File::from(std::io::stdin().as_fd().try_clone_to_owned()?);
        let empty = File::open("/dev/null")?;
        // SAFETY: both descriptors are open, and standard input stays open:
        // dup2 replaces what it names in one step
        if unsafe { libc::dup2(empty.as_raw_fd(), libc::STDIN_FILENO) } == -1 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(input)
    });
}

impl StdinSubscriber {
    /// Feed `tail` from this process's standard input: a pipe from its
    /// first byte to its end, a regular file from where it ends now, as
    /// [`FileTailSubscriber`] does. `None`, with a warning, for a terminal:
    /// nothing is piped in, and a read of it would stop a run in the
    /// background of its shell.
    pub fn start(tail: MetroLogTail) -> Option<SubscriberHandle> {
        take();
        let input = match TAKEN.get() {
            Some(Ok(input)) => input,
            Some(Err(e)) => {
                eprintln!(
                    "WARN: the log is to come from standard input, which cannot be read: {e}"
                );
                return None;
            }
            None => return None,
        };
        if input.is_terminal() {
            eprintln!(
                "WARN: the log is to come from standard input, which is a terminal with nothing piped in; it is not read"
            );
            return None;
        }
        if input.metadata().is_ok_and(|found| found.is_file()) {
            let path = format!("/dev/fd/{}", input.as_raw_fd());
            return Some(FileTailSubscriber::start(path.into(), tail));
        }
        READER.call_once(|| {
            // not waited for at the end of the process: a pipe nobody
            // closes keeps it in its read
            std::thread::spawn(move || queue_lines(BufReader::new(input)));
        });
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let join = tokio::spawn(drain(tail, shutdown_rx));
        Some(SubscriberHandle::new(shutdown_tx, join))
    }
}

fn queue_lines(mut from: impl BufRead) {
    loop {
        let mut line = Vec::new();
        match from.read_until(b'\n', &mut line) {
            Ok(0) => return,
            Ok(_) => {
                LINES
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push_back(String::from_utf8_lossy(&line).into_owned());
                ARRIVED.notify_one();
            }
            Err(e) => {
                eprintln!("smix-metro-log: standard input could not be read further: {e}");
                return;
            }
        }
    }
}

async fn drain(tail: MetroLogTail, mut shutdown_rx: watch::Receiver<bool>) {
    loop {
        let arrived = ARRIVED.notified();
        let lines = std::mem::take(&mut *LINES.lock().unwrap_or_else(PoisonError::into_inner));
        for line in lines.iter().filter(|line| !line.trim().is_empty()) {
            let (level, message) = parse_log_line(line);
            tail.push(level, message);
        }
        tokio::select! {
            () = arrived => {}
            _ = shutdown_rx.wait_for(|stop| *stop) => return,
        }
    }
}
