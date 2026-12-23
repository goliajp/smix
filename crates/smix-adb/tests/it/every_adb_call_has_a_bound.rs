//! A wait for a child process with no limit on it holds the command for as
//! long as adb stays silent, so every place in this crate that waits for a
//! child is listed here with what ends it. A new one is either written with
//! `bounded::output_within` or `AdbClient::run_output`, or named here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const WAITS: [&str; 4] = [".output()", ".status()", ".wait()", ".wait_with_output()"];

/// Each file with a bare wait, how many, and what ends them.
const KNOWN: &[(&str, usize, &str)] = &[
    ("avd.rs", 2, "avdmanager, not adb"),
    (
        "binary.rs",
        2,
        "the reap of an `adb version` just killed, and xattr, not adb",
    ),
    ("bounded.rs", 1, "the reap of a child just killed"),
    ("client/run.rs", 2, "inside one `tokio::time::timeout`"),
    ("recording.rs", 1, "inside `tokio::time::timeout`"),
];

fn sources(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("the crate's sources are readable") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs")
            && !path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s == "tests" || s.ends_with("_tests"))
        {
            into.push(path);
        }
    }
}

// red when any call goes back to a bare `.output()`
#[test]
fn every_wait_for_a_child_is_one_listed_here() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    assert!(files.len() > 30, "only {} sources were read", files.len());
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a source file is text");
        let name = file
            .strip_prefix(&src)
            .expect("it was found under src")
            .display()
            .to_string();
        let shipped = text.split("#[cfg(test)]\nmod tests").next().unwrap_or("");
        for (at, line) in shipped.lines().enumerate() {
            if WAITS.iter().any(|w| line.contains(w)) && !line.trim_start().starts_with("//") {
                found.entry(name.clone()).or_default().push(format!(
                    "{name}:{}: {}",
                    at + 1,
                    line.trim()
                ));
            }
        }
    }
    for (name, count, why) in KNOWN {
        let here = found.remove(*name).unwrap_or_default();
        assert_eq!(here.len(), *count, "{name} ({why}): {here:#?}");
    }
    assert!(
        found.is_empty(),
        "these wait for a child with no limit: {:#?}",
        found.values().flatten().collect::<Vec<_>>()
    );
}
