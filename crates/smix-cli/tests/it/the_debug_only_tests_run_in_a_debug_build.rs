//! The tests of this binary that exist in a debug build only: the stand-in
//! for CoreSimulator's keyboard switch is compiled into debug builds alone,
//! so the tests that drive `sim settings hardware-keyboard=…` through it
//! are behind `cfg(debug_assertions)`, and a release `cargo test` neither
//! runs them nor reports them as ignored. Here, in a debug build, they are
//! read from the sources, found in this binary's own list, and counted: one
//! that is dropped, or compiled out some other way, makes the count short.
#![cfg(debug_assertions)]

use std::path::Path;

/// How many tests in this binary's sources are behind `cfg(debug_assertions)`.
const DEBUG_ONLY_TESTS: usize = 7;

/// This file, whose own test is not one of those it counts.
const THIS: &str = "the_debug_only_tests_run_in_a_debug_build";

/// The `fn` the attribute lines from `at` lead to, with those lines.
fn item_at<'a>(lines: &[&'a str], at: usize) -> Option<(Vec<&'a str>, String)> {
    let mut attrs = Vec::new();
    for line in &lines[at..] {
        let line = line.trim();
        if line.starts_with("#[") {
            attrs.push(line);
            continue;
        }
        let name = line.strip_prefix("fn ")?.split('(').next()?;
        return Some((attrs, name.to_string()));
    }
    None
}

/// Every `module::test` of `text` behind `cfg(debug_assertions)`: all of a
/// file that opens with the inner attribute, otherwise each item under it.
fn debug_only(module: &str, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let whole = lines
        .iter()
        .any(|l| l.trim() == "#![cfg(debug_assertions)]");
    let attr = |i: usize| lines[i].trim_start().starts_with("#[");
    (0..lines.len())
        .filter(|&i| attr(i) && (i == 0 || !attr(i - 1)))
        .filter_map(|i| item_at(&lines, i))
        .filter(|(attrs, _)| {
            attrs.contains(&"#[test]") && (whole || attrs.contains(&"#[cfg(debug_assertions)]"))
        })
        .map(|(_, name)| format!("{module}::{name}"))
        .collect()
}

#[test]
fn every_debug_only_test_is_in_this_build_and_counted() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it");
    let mut wanted = Vec::new();
    let mut files = 0;
    for entry in std::fs::read_dir(&dir).expect("the test sources are readable") {
        let path = entry.expect("a directory entry").path();
        let Some(module) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if path.extension().is_none_or(|e| e != "rs") || module == THIS {
            continue;
        }
        files += 1;
        let text = std::fs::read_to_string(&path).expect("a test source is readable");
        wanted.extend(debug_only(module, &text));
    }
    assert!(files > 100, "only {files} test sources read in {dir:?}");
    let out = std::process::Command::new(std::env::current_exe().expect("this binary"))
        .args(["--list", "--format", "terse"])
        .output()
        .expect("this binary lists its tests");
    assert!(out.status.success(), "{out:?}");
    let listed = String::from_utf8(out.stdout).expect("the list is text");
    let listed: Vec<&str> = listed
        .lines()
        .filter_map(|l| l.strip_suffix(": test"))
        .collect();
    for name in &wanted {
        assert!(
            listed.contains(&name.as_str()),
            "{name} is not in this build: {listed:?}"
        );
    }
    wanted.sort();
    assert_eq!(wanted.len(), DEBUG_ONLY_TESTS, "{wanted:#?}");
}
