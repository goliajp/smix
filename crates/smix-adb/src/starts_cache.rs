//! That an adb binary starts, remembered across commands.
//!
//! Every command that used adb first ran `adb version` to learn whether
//! the binary starts at all (a quarantined Homebrew adb on a Mac hangs
//! rather than failing), 10-20 ms each time. Once a binary has started,
//! that is kept against the file itself — device, inode, size, mtime and
//! ctime — so a binary replaced, or quarantined afterwards (which changes
//! its ctime), is checked again. Only a start is remembered, never a
//! refusal. The note is a fact about this machine, so it lives in the
//! machine directory beside the other things smix knows about it; where the
//! machine has no such directory yet nothing is remembered, and each command
//! checks again: a command that only reads the machine does not create it.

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

fn note_for(machine: &Path, path: &Path) -> Option<PathBuf> {
    let located = located(path)?;
    let mut name = String::new();
    for b in located.to_string_lossy().bytes() {
        name.push(if b.is_ascii_alphanumeric() {
            b as char
        } else {
            '_'
        });
    }
    Some(machine.join("adb-starts").join(name))
}

fn known_in(machine: &Path, path: &Path) -> bool {
    let (Some(note), Some(id)) = (note_for(machine, path), identity(path)) else {
        return false;
    };
    std::fs::read_to_string(note).is_ok_and(|seen| seen == id)
}

fn started_in(machine: &Path, path: &Path) {
    if let (Some(note), Some(id)) = (note_for(machine, path), identity(path)) {
        // not `create_dir_all`: a command that only reads the machine must not create it
        let _ = note.parent().map(std::fs::create_dir);
        let _ = std::fs::write(note, id);
    }
}

/// Whether this very file was seen to start before.
pub(crate) fn known_to_start(path: &Path) -> bool {
    smix_lease::store::machine_root().is_some_and(|machine| known_in(&machine, path))
}

/// Remember that this file started.
pub(crate) fn started(path: &Path) {
    if let Some(machine) = smix_lease::store::machine_root() {
        started_in(&machine, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_seen_to_start_is_known_until_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let machine = dir.path().join("machine");
        std::fs::create_dir(&machine).unwrap();
        let bin = dir.path().join("adb");
        std::fs::write(&bin, "#!/bin/sh\n").unwrap();
        assert!(!known_in(&machine, &bin));
        started_in(&machine, &bin);
        assert!(known_in(&machine, &bin));
        // replaced: another size, another mtime
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&bin, "#!/bin/sh\necho changed\n").unwrap();
        assert!(!known_in(&machine, &bin));
    }

    #[test]
    fn the_note_is_written_under_the_machine_directory_and_nowhere_else() {
        let dir = tempfile::tempdir().unwrap();
        let machine = dir.path().join("machine");
        std::fs::create_dir(&machine).unwrap();
        let bin = dir.path().join("adb");
        std::fs::write(&bin, "#!/bin/sh\n").unwrap();
        started_in(&machine, &bin);
        let notes: Vec<_> = std::fs::read_dir(machine.join("adb-starts"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(notes, [note_for(&machine, &bin).unwrap()]);
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            2,
            "the binary and the machine directory"
        );
    }

    #[test]
    fn a_machine_directory_that_is_not_there_is_not_made() {
        let dir = tempfile::tempdir().unwrap();
        let machine = dir.path().join("machine");
        let bin = dir.path().join("adb");
        std::fs::write(&bin, "#!/bin/sh\n").unwrap();
        started_in(&machine, &bin);
        assert!(!machine.exists());
        assert!(!known_in(&machine, &bin));
    }

    #[test]
    fn a_name_with_no_file_behind_it_is_never_known() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!known_in(dir.path(), &dir.path().join("adb")));
    }
}
