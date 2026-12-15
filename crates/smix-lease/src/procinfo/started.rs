//! When a process started, as a number two processes can be ordered by.

use super::{ProcUnreadable, sys};

/// When `pid` started, in microseconds since the epoch; `Ok(None)` when
/// there is no process with that id.
///
/// The same record [`super::facts`] spells as text for a ledger. That text
/// is local time to the second, which an hour the clocks go back over
/// repeats, so it is compared for being equal and never for which is first.
///
/// # Errors
///
/// The process table could not be asked.
pub fn started(pid: u32) -> Result<Option<i64>, ProcUnreadable> {
    if pid == 0 {
        return Ok(None);
    }
    sys::started_us(pid)
}

#[cfg(test)]
mod tests {
    use super::started;
    use crate::procinfo::{facts, text::lstart};
    use std::process::Command;

    #[test]
    fn a_child_started_after_this_process_and_in_the_second_its_ledger_text_says() {
        let me = std::process::id();
        // two starts in one clock tick of Linux would read as equal
        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut child = Command::new("sleep").arg("30").spawn().expect("sleep");
        let pid = child.id();
        let (at, text) = (started(pid), facts(pid));
        child.kill().expect("end this test's own child");
        child.wait().expect("reap");
        let at = at.expect("the table answers").expect("a live child");
        let mine = started(me).expect("the table answers").expect("this one");
        assert!(mine < at, "{mine} is not before {at}");
        let text = text.expect("the table answers").expect("a live child");
        assert_eq!(lstart(at / 1_000_000), Some(text.started_at));
        assert_eq!(started(pid), Ok(None));
        assert_eq!(started(0), Ok(None));
    }
}
