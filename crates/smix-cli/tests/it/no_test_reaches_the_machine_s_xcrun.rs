//! No smix started here reaches the machine's own `xcrun`: the stand-in
//! comes first on every `PATH` the tests give it, and no test builds a
//! `PATH` of its own from the one the tests were started with.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::scratch::scratch;
use super::the_smix_binary::smix;
use super::xcrun_stand_in::{
    CALLS, DEVICES, host_path, stand_in_bin, system_path, xcrun_calls, xcrun_lists,
};

/// The first directory on `path` holding an executable `xcrun`.
fn first_xcrun(path: &str) -> Option<PathBuf> {
    path.split(':').map(Path::new).find_map(|dir| {
        let xcrun = dir.join("xcrun");
        std::fs::metadata(&xcrun)
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .then(|| dir.to_path_buf())
    })
}

#[test]
fn every_path_given_to_smix_here_finds_the_stand_in_xcrun_first() {
    let command = smix();
    let given = command
        .get_envs()
        .find_map(|(k, v)| (k == "PATH").then_some(v))
        .flatten()
        .expect("smix is given a PATH");
    let given = given.to_str().expect("the PATH is text").to_owned();
    for (name, path) in [
        ("smix()", given),
        ("host_path()", host_path()),
        ("system_path()", system_path()),
    ] {
        assert_eq!(
            first_xcrun(&path).as_deref(),
            Some(stand_in_bin()),
            "{name} reaches another xcrun first: {path}"
        );
    }
}

fn stand_in(args: &[&str], dir: &Path, listing: Option<&str>) -> std::process::Output {
    let mut command = Command::new(stand_in_bin().join("xcrun"));
    command
        .args(args)
        .env_remove(DEVICES)
        .env(CALLS, dir.join("xcrun-calls.log"));
    if let Some(listing) = listing {
        xcrun_lists(&mut command, dir, listing);
    }
    command.output().expect("the stand-in runs")
}

#[test]
fn the_stand_in_lists_no_simulator_or_the_test_s_own_and_refuses_the_rest() {
    let dir = scratch("xcrun-stand-in");
    let listed = stand_in(&["simctl", "list", "devices", "-j"], &dir, None);
    assert!(listed.status.success(), "{listed:?}");
    assert_eq!(
        String::from_utf8_lossy(&listed.stdout).trim(),
        r#"{"devices":{}}"#
    );

    let own = r#"{"devices":{"r":[{"udid":"FAKE-UDID-1","name":"n","state":"Shutdown"}]}}"#;
    let listed = stand_in(&["simctl", "list", "devices", "-j"], &dir, Some(own));
    assert!(listed.status.success(), "{listed:?}");
    assert_eq!(String::from_utf8_lossy(&listed.stdout), own);

    let phones = stand_in(&["devicectl", "list", "devices"], &dir, None);
    assert!(!phones.status.success(), "{phones:?}");
    let said = String::from_utf8_lossy(&phones.stderr);
    assert!(said.contains("xcrun devicectl list devices"), "{said}");

    assert_eq!(
        xcrun_calls(&dir),
        [
            "simctl list devices -j",
            "simctl list devices -j",
            "devicectl list devices"
        ],
    );
}

/// Ways a test could hand smix the `PATH` it was started with, and with it
/// the machine's `xcrun`.
const HOST_PATH_READS: [&str; 3] = ["var(\"PATH\")", "var_os(\"PATH\")", ":/usr/bin"];

#[test]
fn no_test_here_builds_a_path_from_the_one_it_was_started_with() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("it");
    let exempt = [
        "xcrun_stand_in.rs",
        "no_test_reaches_the_machine_s_xcrun.rs",
    ];
    let (mut skipped, mut read) = (0, 0);
    let mut offenders = Vec::new();
    for entry in std::fs::read_dir(&here).expect("the test directory") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let name = path
            .file_name()
            .expect("a file name")
            .to_string_lossy()
            .into_owned();
        if exempt.contains(&name.as_str()) {
            skipped += 1;
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a test file");
        read += 1;
        offenders.extend(
            HOST_PATH_READS
                .iter()
                .filter(|p| text.contains(*p))
                .map(|p| format!("{name}: {p}")),
        );
    }
    assert_eq!(
        skipped,
        exempt.len(),
        "the exempt files were not all found in {}",
        here.display()
    );
    assert!(read > 0, "no test file was read from {}", here.display());
    assert!(
        offenders.is_empty(),
        "use host_path() or system_path(): {offenders:?}"
    );
}
