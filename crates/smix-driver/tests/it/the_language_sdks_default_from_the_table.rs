//! The Swift, Kotlin and TypeScript SDKs look for a target as long as
//! `TargetLook::USUAL_MS` says when the caller names no time. Each carries the
//! value in a generated file; this reads those files against the compiled
//! constant, and counts where an SDK reads the constant and where it writes
//! five seconds by hand.

use regex::Regex;
use smix_driver::TargetLook;
use std::path::{Path, PathBuf};

mod kotlin;
mod swift;
mod typescript;

struct Row {
    /// the SDK's sources, from the repository root
    dir: &'static str,
    extension: &'static str,
    /// the generated file in `dir`, left out of every count
    generated: &'static str,
    /// the name the generated file gives the number
    constant: &'static str,
    literal: &'static str,
    literals: usize,
    uses: &'static str,
    uses_expected: usize,
    also: &'static [(&'static str, usize)],
}

const ROWS: [Row; 3] = [swift::ROW, kotlin::ROW, typescript::ROW];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sources(dir: &Path, extension: &str, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("a directory entry is readable").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "__tests__") {
                sources(&path, extension, into);
            }
        } else if path.extension().is_some_and(|found| found == extension) {
            into.push(path);
        }
    }
}

/// `://` is left alone: it is an address in a string, not a comment
fn without_comments(source: &str) -> String {
    let comment =
        Regex::new(r"(?s)/\*.*?\*/|(?m)(?:^|[^:])//[^\n]*").expect("the pattern compiles");
    comment.replace_all(source, "").into_owned()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn count(pattern: &str, source: &str) -> usize {
    Regex::new(pattern)
        .unwrap_or_else(|e| panic!("{pattern}: {e}"))
        .find_iter(source)
        .count()
}

#[test]
fn the_language_sdks_hold_the_number_the_table_holds() {
    for row in &ROWS {
        let path = repository().join(row.dir).join(row.generated);
        let source = without_comments(&read(&path));
        let number = format!(r"\b{}\b[^=\n]*=\s*([0-9_]+)", row.constant);
        let held: Vec<u64> = Regex::new(&number)
            .expect("the pattern compiles")
            .captures_iter(&source)
            .map(|found| found[1].replace('_', "").parse().expect("digits parse"))
            .collect();
        assert_eq!(
            held,
            [TargetLook::USUAL_MS],
            "{}: {} is not TargetLook::USUAL_MS; run scripts/sdk/gen-target-look.py",
            path.display(),
            row.constant
        );
    }
}

#[test]
fn the_language_sdks_read_the_constant_and_write_no_five_seconds() {
    for row in &ROWS {
        let mut files = Vec::new();
        sources(&repository().join(row.dir), row.extension, &mut files);
        files.retain(|path| path.file_name().is_some_and(|name| name != row.generated));
        assert!(!files.is_empty(), "{}: no source file was read", row.dir);
        let all: String = files
            .iter()
            .map(|path| without_comments(&read(path)) + "\n")
            .collect();

        let five_seconds = (row.literal, row.literals);
        let defaults = (row.uses, row.uses_expected);
        for (pattern, expected) in [five_seconds, defaults].iter().chain(row.also) {
            assert_eq!(
                count(pattern, &all),
                *expected,
                "{}: `{pattern}` over {} files",
                row.dir,
                files.len()
            );
        }
    }
}
