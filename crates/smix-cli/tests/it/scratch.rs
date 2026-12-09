//! A directory of a test's own, gone when the test is: removed when the
//! value is dropped, which a failing assertion does as well.

use std::ffi::OsStr;
use std::path::Path;

pub(crate) struct Scratch(tempfile::TempDir);

/// A new empty directory whose name starts with `smix-<prefix>-`.
pub(crate) fn scratch(prefix: &str) -> Scratch {
    Scratch(
        tempfile::Builder::new()
            .prefix(&format!("smix-{prefix}-"))
            .tempdir()
            .expect("a scratch directory"),
    )
}

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        self.0.path()
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        self.0.path()
    }
}

impl AsRef<OsStr> for Scratch {
    fn as_ref(&self) -> &OsStr {
        self.0.path().as_os_str()
    }
}

#[test]
fn a_scratch_directory_leaves_with_its_owner() {
    let kept = {
        let dir = scratch("scratch-leaves");
        std::fs::write(dir.join("file"), b"1").expect("write");
        assert!(dir.is_dir(), "the directory was not made");
        dir.to_path_buf()
    };
    assert!(!kept.exists(), "{} outlived its owner", kept.display());
}

#[test]
fn a_scratch_directory_leaves_when_its_test_panics() {
    let (tx, rx) = std::sync::mpsc::channel();
    let ran = std::thread::spawn(move || {
        let dir = scratch("scratch-panics");
        tx.send(dir.to_path_buf()).expect("send");
        panic!("the test failed");
    })
    .join();
    assert!(ran.is_err(), "the thread was meant to panic");
    let kept = rx.recv().expect("the path");
    assert!(!kept.exists(), "{} outlived a panic", kept.display());
}
