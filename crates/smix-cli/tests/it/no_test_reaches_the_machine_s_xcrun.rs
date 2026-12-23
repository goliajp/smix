//! No smix started here reaches the machine's own `xcrun`: the stand-in
//! comes first on every `PATH` the tests give it, and no test builds a
//! `PATH` of its own from the one the tests were started with.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::scratch::scratch;
use super::the_smix_binary::smix;
use super::xcrun_stand_in::{
    CALLS, DEVICES, first_on, host_path, stand_in_bin, system_path, xcrun_calls, xcrun_lists,
};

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
            first_on(&path, "xcrun"),
            Some(stand_in_bin().join("xcrun")),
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

/// Ways a test could hand smix the `PATH` it was started with, or the
/// system's own directories without the stand-in before them, and with
/// either the machine's `xcrun`.
const HOST_PATH_READS: [&str; 6] = [
    "var(\"PATH\")",
    "var_os(\"PATH\")",
    ":/usr/bin",
    "/usr/bin:",
    "env_remove(\"PATH\")",
    "command -v",
];

/// Files that clear the environment and give smix only tools of their
/// own, so no `xcrun` is reachable at all. None does today.
const CLEARS_WITH_OWN_TOOLS_ONLY: [&str; 0] = [];

/// Every `.rs` file under `dir`, at any depth.
fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a test directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

/// A call that clears a command's environment, spelled so this file's own
/// text is not read as making one.
const CLEARS: &str = concat!(".env_clear", "()");
const CLEARED_UNSET: &str =
    "a cleared environment (env_clear) without system_path() or host_path()";

/// What one test file does that could reach the machine's `xcrun`.
fn offences(text: &str) -> Vec<&'static str> {
    let mut found: Vec<&str> = HOST_PATH_READS
        .into_iter()
        .filter(|p| text.contains(p))
        .collect();
    // a cleared environment with no PATH falls back to /usr/bin:/bin
    if text.contains(CLEARS) && !text.contains("system_path()") && !text.contains("host_path()") {
        found.push(CLEARED_UNSET);
    }
    found
}

#[test]
fn no_test_here_builds_a_path_from_the_one_it_was_started_with() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("it");
    let exempt = [
        "xcrun_stand_in.rs",
        "no_test_reaches_the_machine_s_xcrun.rs",
    ];
    let mut files = Vec::new();
    rust_files(&here, &mut files);
    let (mut skipped, mut cleared_own) = (0, 0);
    let mut offenders = Vec::new();
    for path in &files {
        let name = path.strip_prefix(&here).expect("under the test directory");
        let name = name.to_string_lossy().into_owned();
        if exempt.contains(&name.as_str()) {
            skipped += 1;
            continue;
        }
        let text = std::fs::read_to_string(path).expect("a test file");
        let mut found = offences(&text);
        if CLEARS_WITH_OWN_TOOLS_ONLY.contains(&name.as_str()) {
            cleared_own += 1;
            found.retain(|o| *o != CLEARED_UNSET);
        }
        offenders.extend(found.into_iter().map(|o| format!("{name}: {o}")));
    }
    assert_eq!(skipped, exempt.len(), "exempt files missing");
    assert_eq!(
        cleared_own,
        CLEARS_WITH_OWN_TOOLS_ONLY.len(),
        "files said to clear with their own tools only are missing"
    );
    let declared = declared_modules(&here);
    let walked: std::collections::BTreeSet<_> = files.iter().cloned().collect();
    assert_eq!(
        walked,
        declared,
        "the walk read {} files, the module tree names {}; walked only {:?}, declared only {:?}",
        files.len(),
        declared.len(),
        walked.difference(&declared).collect::<Vec<_>>(),
        declared.difference(&walked).collect::<Vec<_>>()
    );
    assert!(
        offenders.is_empty(),
        "use host_path() or system_path(): {offenders:?}"
    );
}

/// Every file under `here` the test binary's module tree names, from
/// `main.rs` down: the same set read a different way from the walk above.
fn declared_modules(here: &Path) -> std::collections::BTreeSet<PathBuf> {
    let main = here.join("main.rs");
    let mut seen = std::collections::BTreeSet::new();
    let mut todo = vec![main];
    while let Some(file) = todo.pop() {
        if !file.starts_with(here) || !seen.insert(file.clone()) {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("a declared module");
        let parent = file.parent().expect("a directory");
        let own_dir = match file.file_name().and_then(|n| n.to_str()) {
            Some("main.rs" | "mod.rs") => parent.to_path_buf(),
            _ => parent.join(file.file_stem().expect("a stem")),
        };
        let mut attr: Option<&str> = None;
        for line in text.lines().map(str::trim) {
            if let Some(p) = line
                .strip_prefix("#[path = \"")
                .and_then(|r| r.strip_suffix("\"]"))
            {
                attr = Some(p);
                continue;
            }
            let decl = line
                .strip_prefix("pub(super) ")
                .or_else(|| line.strip_prefix("pub(crate) "))
                .or_else(|| line.strip_prefix("pub "))
                .unwrap_or(line);
            if let Some(name) = decl.strip_prefix("mod ").and_then(|r| r.strip_suffix(';')) {
                let target = match attr {
                    Some(p) => parent.join(p),
                    None => own_dir.join(format!("{name}.rs")),
                };
                todo.push(normal(&target));
            }
            attr = None;
        }
    }
    seen
}

/// `path` with its `..` steps taken, without asking the file system.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}
