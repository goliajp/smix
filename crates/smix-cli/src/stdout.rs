//! What `print!` and `println!` do in this crate.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set once stdout's reader has gone; every later write is dropped.
static STDOUT_READER_LEFT: AtomicBool = AtomicBool::new(false);

/// A write to stdout that failed with something other than its reader
/// leaving.
#[derive(Debug)]
pub(crate) struct Unwritable(std::io::Error);

impl Unwritable {
    /// Say so on stderr, in the error's own words.
    pub(crate) fn say(&self) {
        eprintln!("error: stdout could not be written: {}", self.0);
    }

    /// Say so and end smix with exit 1.
    pub(crate) fn exit(&self) -> ! {
        self.say();
        std::process::exit(1);
    }
}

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
    if let Err(gone) = try_put_stdout(args) {
        gone.exit();
    }
}

/// [`put_stdout`] for a caller that has something to stop before smix
/// ends: the failure is handed back instead of ending smix.
pub(crate) fn try_put_stdout(args: std::fmt::Arguments<'_>) -> Result<(), Unwritable> {
    put(|out| out.write_fmt(args))
}

/// Bytes, not text, onto stdout, flushed: a PNG has no line end to flush
/// it, and a failed flush at exit would go unsaid. See [`write_stdout`].
pub(crate) fn put_stdout_bytes(bytes: &[u8]) {
    if let Err(gone) = put(|out| out.write_all(bytes).and_then(|()| out.flush())) {
        gone.exit();
    }
}

fn put(
    write: impl FnOnce(&mut std::io::StdoutLock<'_>) -> std::io::Result<()>,
) -> Result<(), Unwritable> {
    if STDOUT_READER_LEFT.load(Ordering::Relaxed) {
        return Ok(());
    }
    match write(&mut std::io::stdout().lock()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {
            STDOUT_READER_LEFT.store(true, Ordering::Relaxed);
            Ok(())
        }
        Err(e) => Err(Unwritable(e)),
    }
}
