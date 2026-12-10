//! Which commands have a test that builds their result from every value
//! they take and everything they can read, through [`super::held`].
//!
//! The source is read, not a list kept by hand: a walk test that is
//! deleted, renamed away from `every_…` or no longer calls `held` drops its
//! command from what is found. sim permission, settings, posture and
//! keyboard have walks of their own shape (their results carry more than
//! the common fields) and are not counted here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).expect("the source tree is readable");
    for entry in entries {
        let path = entry.expect("a directory entry is readable").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The name of the fn `at` is inside of, when that fn is a `#[test]`: the
/// nearest `fn` before `at`, with `#[test]` among the lines just above it.
fn test_around(text: &str, at: usize) -> Option<&str> {
    let start = text[..at].rfind("fn ")?;
    let name = text[start + 3..].split('(').next()?.trim();
    let line_start = text[..start].rfind('\n')?;
    let above: Vec<&str> = text[..line_start].lines().rev().take(4).collect();
    let attributes = above
        .iter()
        .take_while(|l| l.trim_start().starts_with("#[") || l.trim_start().starts_with("///"));
    attributes
        .into_iter()
        .any(|l| l.trim() == "#[test]")
        .then_some(name)
}

/// Each command named as the first argument of a `held(…)` call inside a
/// `#[test] fn every_…`, with the tests that name it.
fn walks() -> (BTreeMap<String, BTreeSet<String>>, usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for path in &files {
        let text = std::fs::read_to_string(path).expect("a source file is readable");
        if !text.contains("crate::outcome::held::") {
            continue;
        }
        for (at, _) in text.match_indices("held(\"") {
            let verb = text[at + 6..].split('"').next().unwrap_or_default();
            let Some(test) = test_around(&text, at) else {
                continue;
            };
            if test.starts_with("every_") {
                let file = path.strip_prefix(&root).unwrap_or(path).display();
                found
                    .entry(verb.to_owned())
                    .or_default()
                    .insert(format!("{file}::{test}"));
            }
        }
    }
    (found, files.len())
}

#[test]
fn a_result_is_built_for_every_variant_in_thirteen_commands() {
    let (found, files) = walks();
    assert!(files > 200, "only {files} source files were read");
    let want: BTreeSet<&str> = [
        "sim lock",
        "sim wake",
        "sim stay-awake",
        "sim orientation",
        "sim locale",
        "sim accessibility",
        "sim navigation",
        "sim clear-data",
        "sim push",
        "sim notification tap",
        "sim split",
        "sim reverse",
        "window-size",
    ]
    .into();
    let got: BTreeSet<&str> = found.keys().map(String::as_str).collect();
    assert_eq!(
        got.intersection(&want).count(),
        13,
        "commands with a walk test over every value: {found:#?}"
    );
    // walks written after the thirteen, for the other commands whose result
    // is built from an enum
    let later: BTreeSet<&str> = ["press-key", "runner down"].into();
    assert_eq!(
        got.difference(&want).copied().collect::<BTreeSet<_>>(),
        later,
        "walk tests found: {found:#?}"
    );
}
