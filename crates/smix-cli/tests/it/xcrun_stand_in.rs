//! The `xcrun` every smix started here finds first on `PATH`.
//!
//! smix asks `xcrun simctl list devices -j` which simulators there are and
//! `xcrun devicectl list devices` which phones. A test that let it reach
//! the machine's own `xcrun` read the developer's simulators and phones,
//! so its result depended on the machine it ran on, and each listing could
//! wait up to a minute for CoreSimulator on a machine that had just
//! started. The stand-in answers the simulator listing with no simulators,
//! or with the file a test names in `XCRUN_STAND_IN_DEVICES`, and fails
//! every other call with a line naming it. Each call is appended, its
//! arguments on one line, to the file `XCRUN_STAND_IN_CALLS` names, or to
//! one log for the whole test binary when a test names none. That shared
//! log is read by no test: it is only for a person looking into what a run
//! asked. Every test binary sharing the target directory appends to it, so
//! a test that needs its own calls names its own log with `xcrun_lists`
//! (or `XCRUN_STAND_IN_CALLS`) and reads it with `xcrun_calls`.
//!
//! A test with an `xcrun` of its own puts that directory before the
//! stand-in, so its own answers win. On Linux, which has no `xcrun`,
//! smix meets the stand-in all the same and hears of no simulators, so a
//! test reads the same calls on both systems.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The variable naming the file each call is appended to.
pub(crate) const CALLS: &str = "XCRUN_STAND_IN_CALLS";
/// The variable naming the file the simulator listing is read from.
pub(crate) const DEVICES: &str = "XCRUN_STAND_IN_DEVICES";

/// The directory whose only file is the stand-in `xcrun`, written once
/// per test binary.
pub(crate) fn stand_in_bin() -> &'static Path {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("xcrun-stand-in");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).expect("the target directory is writable");
        let calls = dir.join("calls.log");
        // this run's calls only; a log left by an earlier run is not one.
        // another test binary may have removed it first
        if let Err(e) = std::fs::remove_file(&calls)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            panic!("the target directory is writable: {e}");
        }
        let script = format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$*\" >> \"${{{CALLS}:-{calls}}}\"\n\
             if [ \"$*\" = 'simctl list devices -j' ]; then\n\
             \x20 if [ -n \"${{{DEVICES}:-}}\" ]; then exec cat \"${DEVICES}\"; fi\n\
             \x20 echo '{{\"devices\":{{}}}}'\n\
             \x20 exit 0\n\
             fi\n\
             echo \"xcrun stand-in: no answer for: xcrun $*\" >&2\n\
             exit 1\n",
            calls = calls.display()
        );
        // renamed into place: another test binary may be running the one there
        let part = bin.join(format!("xcrun.{}", std::process::id()));
        std::fs::write(&part, script).expect("the target directory is writable");
        let mut perm = std::fs::metadata(&part)
            .expect("just written")
            .permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
        std::fs::set_permissions(&part, perm).expect("the target directory is writable");
        std::fs::rename(&part, bin.join("xcrun")).expect("the target directory is writable");
        bin
    })
}

/// The stand-in, then the `PATH` the tests were started with: the path a
/// test puts its own tools in front of.
pub(crate) fn host_path() -> String {
    format!(
        "{}:{}",
        stand_in_bin().display(),
        std::env::var("PATH").expect("PATH is set")
    )
}

/// The first executable `tool` in the directories of `path`.
pub(crate) fn first_on(path: &str, tool: &str) -> Option<PathBuf> {
    path.split(':')
        .map(|dir| Path::new(dir).join(tool))
        .find(|path| {
            std::fs::metadata(path).is_ok_and(|m| {
                m.is_file()
                    && std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0
            })
        })
}

/// The first executable `tool` on `host_path()`: for `xcrun`, the stand-in.
pub(crate) fn on_host_path(tool: &str) -> Option<PathBuf> {
    first_on(&host_path(), tool)
}

/// The stand-in, then the system's own directories, for a test that
/// clears the environment.
pub(crate) fn system_path() -> String {
    format!("{}:/usr/bin:/bin", stand_in_bin().display())
}

/// Have `command`'s stand-in list the simulators in `listing` (simctl's
/// JSON) and append its calls to `dir`'s own log.
pub(crate) fn xcrun_lists(command: &mut Command, dir: &Path, listing: &str) {
    let devices = dir.join("xcrun-devices.json");
    std::fs::write(&devices, listing).expect("the test's directory is writable");
    command
        .env(DEVICES, devices)
        .env(CALLS, dir.join("xcrun-calls.log"));
}

/// Every call the stand-in was given under `xcrun_lists(_, dir, _)`, in
/// order.
pub(crate) fn xcrun_calls(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("xcrun-calls.log"))
        .map_or_else(|_| Vec::new(), |l| l.lines().map(str::to_string).collect())
}
