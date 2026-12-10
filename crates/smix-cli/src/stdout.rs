//! What `print!` and `println!` do in this crate.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set once stdout's reader has gone; every later write is dropped.
static STDOUT_READER_LEFT: AtomicBool = AtomicBool::new(false);

/// A reader that stops reading (`smix sim list | head -1`) is not a
/// failure of the work: smix stops writing and finishes, and the exit code
/// reports the work. SIGPIPE's default would also kill smix when a child it
/// feeds on stdin exits early, and exiting at once would leave a device
/// halfway through a flow. No command relies on SIGPIPE to stop.
///
/// Any other write error ends smix with exit 1 and a line on stderr in the
/// error's own words: the caller can read nothing on stdout, so nothing
/// the command would print there can still reach it.
pub(crate) fn write_stdout(args: std::fmt::Arguments<'_>) {
    // with `--json` stdout carries the command's object and nothing else
    if crate::outcome::json() {
        return;
    }
    put_stdout(args);
}

/// Write to stdout whatever the output mode; see [`write_stdout`].
pub(crate) fn put_stdout(args: std::fmt::Arguments<'_>) {
    if STDOUT_READER_LEFT.load(Ordering::Relaxed) {
        return;
    }
    if let Err(e) = std::io::stdout().lock().write_fmt(args) {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            STDOUT_READER_LEFT.store(true, Ordering::Relaxed);
            return;
        }
        eprintln!("error: stdout could not be written: {e}");
        std::process::exit(1);
    }
}
