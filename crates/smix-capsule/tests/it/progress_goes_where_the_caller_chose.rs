//! This crate's progress lines go through one entry, so a caller can send
//! them all to stderr.
//!
//! `runner up --json` printed "runner up: …" lines on stdout beside the
//! object a program was parsing: the command line muted its own printing
//! and this crate's went straight to stdout.

use std::path::{Path, PathBuf};

/// Every `.rs` file under `root` with its text. Read with nothing from
/// outside this crate, so the test runs wherever the package is unpacked.
fn rust_files(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
        for entry in entries {
            let path = entry
                .unwrap_or_else(|e| panic!("cannot read an entry of {}: {e}", dir.display()))
                .path();
            if path.is_dir() {
                todo.push(path);
            } else if path.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
                out.push((path, text));
            }
        }
    }
    out
}

/// The files that write to stdout themselves, and why each may.
const WRITES_STDOUT: [(&str, &str); 2] = [
    ("progress.rs", "the entry every progress line goes through"),
    (
        "runner/supervise.rs",
        "the event lines `runner supervise` exists to print",
    ),
];

/// Ways to reach stdout that the crate's own `println!` does not cover.
const AROUND_THE_ENTRY: [&str; 4] = ["std::println!", "std::print!", " print!(", "stdout()"];

#[test]
fn every_progress_line_goes_through_the_one_entry() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = rust_files(&src);
    assert!(
        files.len() > 40,
        "read {} files of {}",
        files.len(),
        src.display()
    );

    let defining: Vec<&(PathBuf, String)> = files
        .iter()
        .filter(|(_, text)| text.contains("macro_rules! println"))
        .collect();
    let [(defined_in, lib)] = defining.as_slice() else {
        panic!(
            "the crate's own `println!` is defined in {} files, and one definition is read",
            defining.len()
        );
    };
    assert_eq!(defined_in, &src.join("lib.rs"));
    let entry = lib.find("macro_rules! println").expect("found above");
    let first_module = lib.find("\nmod ").expect("lib.rs declares modules");
    assert!(
        entry < first_module && lib[entry..first_module].contains("$crate::progress::say("),
        "`println!` must be defined above the first module and write through `progress::say`, \
         or the modules get std's"
    );

    let mut found = Vec::new();
    let mut excused = Vec::new();
    for (path, text) in &files {
        let rel = path.strip_prefix(&src).expect("read from src");
        let rel = rel.to_str().expect("a source path is UTF-8");
        let hits: Vec<&str> = AROUND_THE_ENTRY
            .iter()
            .copied()
            .filter(|way| text.contains(way))
            .collect();
        if hits.is_empty() {
            continue;
        }
        if WRITES_STDOUT.iter().any(|(file, _)| *file == rel) {
            excused.push(rel.to_string());
        } else {
            found.push(format!("{rel}: {}", hits.join(", ")));
        }
    }
    assert!(
        found.is_empty(),
        "these write to stdout around `progress::say`, so `--json` cannot move them to stderr:\n{}",
        found.join("\n")
    );
    // an excuse that excuses nothing has outlived its file
    excused.sort();
    let mut listed: Vec<&str> = WRITES_STDOUT.iter().map(|(file, _)| *file).collect();
    listed.sort_unstable();
    assert_eq!(
        excused, listed,
        "the files excused are the files that need it"
    );
}

#[test]
fn the_destination_is_chosen_once_and_kept() {
    // the only test in this binary that chooses, so the order of tests
    // cannot change what it reads first
    assert!(!smix_capsule::progress::goes_to_stderr());
    smix_capsule::progress::to_stderr();
    assert!(smix_capsule::progress::goes_to_stderr());
}
