//! Which commands have a test that builds their result from every value
//! they take and everything they can read, through [`super::held`].
//!
//! The source is read, not a list kept by hand: a walk test that is
//! deleted, renamed away from `every_…` or no longer calls `held` drops its
//! command from what is found. A walk counts only when the compiler holds
//! it to every value: it loops, and it matches an enum of this repository
//! with no `_` arm or walks [`super::devices`], which does. sim permission,
//! settings, posture and keyboard have walks of their own shape (their
//! results carry more than the common fields) and are not counted here.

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

/// The text of the block that opens at the first `{` from `from`.
fn block(text: &str, from: usize) -> &str {
    let open = from + text[from..].find('{').expect("a block opens");
    let mut depth = 0;
    for (i, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &text[open + 1..open + i];
                }
            }
            _ => {}
        }
    }
    panic!("a block that never closes at {from}")
}

/// The patterns of a `match` block's arms: the text before each `=>` that
/// is not nested in a bracket.
fn arms(block: &str) -> Vec<&str> {
    let (mut depth, mut start, mut patterns) = (0i32, 0, Vec::new());
    let bytes = block.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => {
                depth -= 1;
                if depth == 0 && b == b'}' {
                    start = i + 1;
                }
            }
            b',' if depth == 0 => start = i + 1,
            b'=' if depth == 0 && bytes.get(i + 1) == Some(&b'>') => {
                patterns.push(block[start..i].trim());
                start = i + 2;
            }
            _ => {}
        }
    }
    patterns
}

/// Whether `body` matches a value of a named enum (an arm names a
/// `Type::Variant`) with no `_` arm, which the compiler holds to every
/// variant.
fn matches_every_variant(body: &str) -> bool {
    body.match_indices("match ").any(|(at, _)| {
        let before = body[..at].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            return false;
        }
        let patterns = arms(block(body, at));
        let wild = patterns.iter().any(|p| *p == "_" || p.starts_with("_ if "));
        !patterns.is_empty() && !wild && patterns.iter().any(|p| p.contains("::"))
    })
}

/// Whether a walk loops over values the compiler holds to every variant:
/// an enum it matches with no `_` arm, or the kinds of device that
/// [`super::devices`] matches.
fn every_value_is_walked(body: &str, devices_matched: bool) -> bool {
    let loops = body.contains("for ") && body.contains(" in ");
    loops && (matches_every_variant(body) || (devices_matched && body.contains("devices()")))
}

/// Each command named as the first argument of a `held(…)` call inside a
/// `#[test] fn every_…`, with the tests that name it, and the walks that
/// are not held to every value.
fn walks() -> (BTreeMap<String, BTreeSet<String>>, Vec<String>, usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let held_rs =
        std::fs::read_to_string(root.join("outcome").join("held.rs")).expect("held.rs is readable");
    let devices_at = held_rs
        .find("fn devices()")
        .expect("held.rs defines devices()");
    let devices_matched = matches_every_variant(block(&held_rs, devices_at));
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut unheld = Vec::new();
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
                let name = format!("{file}::{test}");
                let fn_at = text[..at].rfind("fn ").expect("test_around found a fn");
                if !every_value_is_walked(block(&text, fn_at), devices_matched) {
                    unheld.push(name.clone());
                }
                found.entry(verb.to_owned()).or_default().insert(name);
            }
        }
    }
    (found, unheld, files.len())
}

#[test]
fn a_result_is_built_for_every_variant_in_thirteen_commands() {
    let (found, unheld, files) = walks();
    assert!(files > 200, "only {files} source files were read");
    assert!(
        unheld.is_empty(),
        "walks that loop over no enum matched with no `_` arm, nor over devices(): {unheld:#?}"
    );
    let walked: usize = found.values().map(BTreeSet::len).sum();
    assert_eq!(walked, 15, "walk tests found: {found:#?}");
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
