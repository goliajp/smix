//! What `--host` does once the command over there has finished or been
//! stopped: bring its outputs back, stop what is left, say what stayed.

use std::process::Stdio;

use super::{Staged, rsync, ssh};

/// What to say when the staging directory over there was not removed.
/// The command's own exit code is not changed by it.
pub(super) fn cleanup_note(
    host: &str,
    base: &str,
    rm: std::io::Result<std::process::ExitStatus>,
) -> Option<String> {
    let why = match rm {
        Ok(st) if st.success() => return None,
        Ok(st) => format!("exited {st}"),
        Err(e) => e.to_string(),
    };
    Some(format!(
        "warning: --host: the staging directory ~/{base} on {host} was not removed ({why}); \
         remove it with: ssh {host} 'rm -rf ~/{base}'"
    ))
}

/// Stop the command running over there, and what it started.
pub(super) fn end_remote(host: &str, pid: u32) -> Result<(), String> {
    let script = format!(
        "t() {{ for k in $(pgrep -P \"$1\"); do t \"$k\"; done; kill \"$1\" 2>/dev/null; }}; t {pid}"
    );
    let look = format!("ssh {host} 'ps -o pid,command -p {pid}; pgrep -lP {pid}'");
    match ssh(host).arg(script).stdin(Stdio::null()).status() {
        Ok(st) if st.success() => Ok(()),
        Ok(st) => Err(format!(
            "stopping pid {pid} on {host} exited {st} (it may have ended already); \
             see what is left with {look}"
        )),
        Err(e) => Err(format!(
            "could not reach {host} to stop pid {pid}: {e}; see what is left with {look}"
        )),
    }
}

/// Copy each output the command wrote back to the path it was given. One
/// the command did not write (it failed first) is left alone: its own
/// error has said why.
pub(super) fn bring_back(host: &str, staged: &[Staged]) {
    for s in staged.iter().filter(|s| s.output) {
        let exists = ssh(host)
            .arg(format!("test -e \"$HOME/{}\"", s.remote))
            .status()
            .is_ok_and(|st| st.success());
        if !exists {
            continue;
        }
        let not_back = |why: String| {
            eprintln!(
                "warning: --host: {} was written there and not brought back: {why}",
                s.local.display()
            );
        };
        if let Some(dir) = s.local.parent().filter(|d| !d.as_os_str().is_empty())
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            not_back(format!("could not create {}: {e}", dir.display()));
            continue;
        }
        // a directory comes back as its contents into the path given
        let from = format!("{host}:{}/", s.remote);
        let file = format!("{host}:{}", s.remote);
        let is_dir = ssh(host)
            .arg(format!("test -d \"$HOME/{}\"", s.remote))
            .status()
            .is_ok_and(|st| st.success());
        let result = if is_dir {
            rsync(&from, &format!("{}/", s.local.display()))
        } else {
            rsync(&file, &s.local.to_string_lossy())
        };
        if let Err(why) = result {
            not_back(why);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_staging_directory_left_behind_is_said() {
        use std::os::unix::process::ExitStatusExt;
        let base = ".cache/smix-host/abc";
        for rm in [
            Ok(std::process::ExitStatus::from_raw(255 << 8)),
            Err(std::io::Error::other("ssh not found")),
        ] {
            let note = cleanup_note("mini2", base, rm);
            let Some(text) = note else {
                panic!("expected a note for a staging directory that was not removed");
            };
            assert!(text.contains("~/.cache/smix-host/abc"), "{text}");
            assert!(
                text.contains("ssh mini2 'rm -rf ~/.cache/smix-host/abc'"),
                "the note says how to remove it: {text}"
            );
        }
        assert_eq!(
            cleanup_note("mini2", base, Ok(std::process::ExitStatus::from_raw(0))),
            None
        );
    }
}
