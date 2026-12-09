//! `verified: true` is built in one place, from a value that was read.
//!
//! A result's `verified` was a variant any command could write, read or
//! not. It is now built by one constructor that is handed what was read
//! back, and a command names the variant only to match on it.

use super::source_tree;
use std::path::Path;

/// The file that builds the variant.
const BUILT_IN: &str = "outcome/verified.rs";

/// Places outside it that build a verified result from what they read.
const CALLS: usize = 61;

/// Places outside it that match on a verified result.
const MATCHED: usize = 26;

/// A line of source with its comment taken off.
fn code(line: &str) -> &str {
    line.split("//").next().unwrap_or(line)
}

#[test]
fn a_verified_yes_is_built_only_by_the_constructor_that_takes_what_was_read() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = source_tree::files(&root, "rs");
    assert!(src.len() > 100, "only {} files read under src/", src.len());
    let mut direct = Vec::new();
    let (mut calls, mut matched, mut own) = (0, 0, None);
    for (path, text) in &src {
        let inside = path.strip_prefix(&root).expect("under src/");
        if inside == Path::new(BUILT_IN) {
            own = Some(text);
            continue;
        }
        for (n, line) in text.lines().enumerate() {
            let line = code(line);
            calls += line.matches("Verified::read_as_asked(").count();
            let named = line.matches("Verified::Yes").count();
            let patterns = line.matches("Verified::Yes(_)").count();
            matched += patterns;
            if named != patterns {
                direct.push(format!("{}:{}", inside.display(), n + 1));
            }
        }
    }
    assert!(
        direct.is_empty(),
        "{} place(s) outside {BUILT_IN} name `Verified::Yes` other than to match on it:\n{}",
        direct.len(),
        direct.join("\n")
    );
    assert_eq!(calls, CALLS, "places that build a verified result");
    assert_eq!(matched, MATCHED, "places that match on a verified result");
    let own = own.unwrap_or_else(|| panic!("no {BUILT_IN} under src/"));
    let own: String = own.lines().map(code).collect::<Vec<_>>().join("\n");
    assert_eq!(
        own.matches("Yes(Seen(()))").count(),
        1,
        "{BUILT_IN} builds the variant in one place"
    );
    assert_eq!(
        own.matches("pub(crate) struct Seen(());").count(),
        1,
        "what the variant carries can be built only in {BUILT_IN}"
    );
}
