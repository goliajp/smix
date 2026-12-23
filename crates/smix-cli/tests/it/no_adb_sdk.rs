//! An Android SDK whose only adb is a stand-in that lists no device and
//! fails at everything else.
//!
//! A refused adb server port alone does not keep smix away from the
//! machine's adb: smix then runs the adb client it resolves
//! (`ANDROID_HOME`, `ANDROID_SDK_ROOT`, the SDK under `HOME`, `PATH`, in
//! that order), and that client starts a new server on the port, which
//! finds the real emulators. `ANDROID_HOME` is looked at first and this
//! SDK's `platform-tools/adb` always exists, so neither `ANDROID_SDK_ROOT`
//! nor the SDK under the developer's `HOME` is reached.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const LISTS_NONE: &str =
    "#!/bin/sh\n[ \"$1\" = devices ] && exec echo 'List of devices attached'\nexit 1\n";

/// The SDK for `ANDROID_HOME`, written once per test binary.
pub(crate) fn no_adb_sdk() -> &'static Path {
    static SDK: OnceLock<PathBuf> = OnceLock::new();
    SDK.get_or_init(|| {
        let sdk = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-adb-sdk");
        let tools = sdk.join("platform-tools");
        std::fs::create_dir_all(&tools).expect("the target directory is writable");
        // renamed into place: another test binary may be running the one there
        let part = tools.join(format!("adb.{}", std::process::id()));
        std::fs::write(&part, LISTS_NONE).expect("the target directory is writable");
        let mut perm = std::fs::metadata(&part)
            .expect("just written")
            .permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
        std::fs::set_permissions(&part, perm).expect("the target directory is writable");
        std::fs::rename(&part, tools.join("adb")).expect("the target directory is writable");
        sdk
    })
}

/// A temporary directory whose `sdk/platform-tools/adb` lists no device, for a test
/// that points `ANDROID_HOME` at `sdk` and may never write an adb there:
/// without one smix would go on to the adb on `PATH`, the machine's.
pub(crate) fn dir_with_failing_adb() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temp dir is available in tests");
    let tools = dir.path().join("sdk").join("platform-tools");
    std::fs::create_dir_all(&tools).expect("the temp dir is writable");
    let adb = tools.join("adb");
    std::fs::write(&adb, LISTS_NONE).expect("the temp dir is writable");
    let mut perm = std::fs::metadata(&adb).expect("just written").permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
    std::fs::set_permissions(&adb, perm).expect("the temp dir is writable");
    dir
}
