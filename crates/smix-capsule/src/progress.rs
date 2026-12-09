//! Where this crate's progress lines go.
//!
//! Bringing a runner up or taking it down says what it is doing, a line at
//! a time, and scripts read those lines on stdout. A caller whose stdout
//! carries something a program parses (a command's JSON object) sends them
//! to stderr instead, once, before the work starts.
//!
//! Every `println!` in this crate is [`say`]: the macro is defined in
//! `lib.rs` above the modules, so none of them writes to stdout on its own.

use std::sync::atomic::{AtomicBool, Ordering};

static TO_STDERR: AtomicBool = AtomicBool::new(false);

/// From now on this crate's progress lines go to stderr.
pub fn to_stderr() {
    TO_STDERR.store(true, Ordering::Relaxed);
}

/// Whether [`to_stderr`] was asked for.
pub fn goes_to_stderr() -> bool {
    TO_STDERR.load(Ordering::Relaxed)
}

/// Write one progress line where the caller chose.
#[doc(hidden)]
pub fn say(line: std::fmt::Arguments<'_>) {
    if goes_to_stderr() {
        eprintln!("{line}");
    } else {
        std::println!("{line}");
    }
}
