//! That an adb binary starts, remembered across commands.
//!
//! Every command that used adb first ran `adb version` to learn whether
//! the binary starts at all (a quarantined Homebrew adb on a Mac hangs
//! rather than failing), 10-20 ms each time. Once a binary has started,
//! that is kept against the file itself — device, inode, size, mtime and
//! ctime — so a binary replaced, or quarantined afterwards (which changes
//! its ctime), is checked again. Only a start is remembered, never a
//! refusal. The note lives in the temporary directory: losing it costs one
//! check.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// `path` as a file, found on `PATH` when it names no directory.
fn located(path: &Path) -> Option<PathBuf> {
    if path.components().count() > 1 {
        return path.is_file().then(|| path.to_path_buf());
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|dir| dir.join(path))
        .find(|p| p.is_file())
}

/// What identifies this file's contents and attributes as they are now.
fn identity(path: &Path) -> Option<String> {
    let m = std::fs::metadata(located(path)?).ok()?;
    Some(format!(
        "{}:{}:{}:{}.{}:{}.{}",
        m.dev(),
        m.ino(),
        m.size(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec()
    ))
}

fn note_for(path: &Path) -> Option<PathBuf> {
    let located = located(path)?;
    let mut name = String::from("smix-adb-starts-");
    for b in located.to_string_lossy().bytes() {
        name.push(if b.is_ascii_alphanumeric() {
            b as char
        } else {
            '_'
        });
    }
    Some(std::env::temp_dir().join(name))
}

/// Whether this very file was seen to start before.
pub(crate) fn known_to_start(path: &Path) -> bool {
    let (Some(note), Some(id)) = (note_for(path), identity(path)) else {
        return false;
    };
    std::fs::read_to_string(note).is_ok_and(|seen| seen == id)
}

/// Remember that this file started.
pub(crate) fn started(path: &Path) {
    if let (Some(note), Some(id)) = (note_for(path), identity(path)) {
        let _ = std::fs::write(note, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_seen_to_start_is_known_until_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("adb");
        std::fs::write(&bin, "#!/bin/sh\n").unwrap();
        assert!(!known_to_start(&bin));
        started(&bin);
        assert!(known_to_start(&bin));
        // replaced: another size, another mtime
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&bin, "#!/bin/sh\necho changed\n").unwrap();
        assert!(!known_to_start(&bin));
        let _ = std::fs::remove_file(note_for(&bin).unwrap());
    }

    #[test]
    fn a_name_with_no_file_behind_it_is_never_known() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!known_to_start(&dir.path().join("adb")));
    }
}
