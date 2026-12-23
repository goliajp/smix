//! The arguments of one process, kept apart.

use super::{ProcUnreadable, facts, sys};

/// The arguments of `pid`, its program first; `Ok(None)` when there is no
/// process with that id.
///
/// [`facts`] gives them joined by spaces, where `sh -c 'a b'` and an
/// argument with a space in it cannot be told from separate words. Where
/// the system does not hand out the arguments, the one entry is the
/// bracketed name `ps` shows.
///
/// # Errors
///
/// The process table could not be asked.
pub fn args(pid: u32) -> Result<Option<Vec<String>>, ProcUnreadable> {
    Ok(facts(pid)?.map(|f| sys::argv(pid).unwrap_or_else(|| vec![f.cmd])))
}

#[cfg(test)]
mod tests {
    use super::args;
    use std::process::Command;

    #[test]
    fn an_argument_with_spaces_is_one_argument() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "read held; true", "a b"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("sh starts");
        let want = ["/bin/sh", "-c", "read held; true", "a b"];
        // the new image's arguments may not be in place yet
        let seen = (0..200).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            args(child.id()).is_ok_and(|a| a.is_some_and(|a| a == want))
        });
        let last = args(child.id());
        drop(child.stdin.take());
        child.wait().expect("reap");
        assert!(seen, "{last:?}");
    }
}
