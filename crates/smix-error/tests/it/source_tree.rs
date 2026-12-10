//! A source tree read whole, for the tests that pin an assertion to source
//! text: a function moved to another file of the same tree is still found,
//! and one that is gone or written twice fails with a sentence that says
//! which, instead of a panic about where the file used to be.
//!
//! Shared by several crates' test harnesses through `#[path]`; each uses a
//! different part of it, hence the allowance.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// Every file under `root` whose extension is `ext`, recursively, with its
/// text, sorted by path.
pub fn files(root: &Path, ext: &str) -> Vec<(PathBuf, String)> {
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
            } else if path.extension().is_some_and(|x| x == ext) {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
                out.push((path, text));
            }
        }
    }
    out.sort();
    out
}

/// The one file whose text contains `marker`; otherwise a sentence saying
/// that none does, or naming every file that does.
pub fn one_file_with<'a>(
    files: &'a [(PathBuf, String)],
    marker: &str,
) -> Result<&'a (PathBuf, String), String> {
    let found: Vec<&(PathBuf, String)> = files.iter().filter(|(_, t)| t.contains(marker)).collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(format!(
            "none of the {} files read contains `{marker}` — it was removed, or renamed",
            files.len()
        )),
        many => Err(format!(
            "`{marker}` is in {} files, and this reads one: {}",
            many.len(),
            many.iter()
                .map(|(p, _)| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// `text` with whole-line `//` comments removed: prose that
/// names a forbidden line is not that line.
pub fn code_only(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// What each `call` in `code` is handed, in order: the text from the
/// parenthesis that ends `call` to the one that closes it, over as many
/// lines as it takes; `None` for a call that `code` does not close.
pub fn arguments_of<'a>(code: &'a str, call: &str) -> Vec<Option<&'a str>> {
    assert!(
        call.ends_with('('),
        "`{call}` ends where its arguments begin"
    );
    code.match_indices(call)
        .map(|(at, _)| {
            let rest = &code[at + call.len()..];
            let mut depth = 1usize;
            for (i, c) in rest.char_indices() {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    return Some(rest[..i].trim());
                }
            }
            None
        })
        .collect()
}

/// Whether `argument` is written out where it is passed, so that nothing
/// read can be in it: `true`, `false`, `()`, a string, a number, or a
/// path that ends in a capitalised name (`Kind::Variant`, `unit::CONSTANT`),
/// each with or without `&` before it.
pub fn is_written_out(argument: &str) -> bool {
    let value = argument.trim().trim_start_matches('&').trim();
    let path = value.contains("::")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':')
        && value
            .rsplit("::")
            .next()
            .is_some_and(|last| last.starts_with(|c: char| c.is_ascii_uppercase()));
    matches!(value, "true" | "false" | "()" | "")
        || value.starts_with('"')
        || value.starts_with(|c: char| c.is_ascii_digit())
        || path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_written_out_where_it_is_passed_is_told_from_a_binding() {
        let code = "f(&false); f(&Wake::Awake); f(\n    &(port, up),\n); f(g(&read)); f(";
        assert_eq!(
            arguments_of(code, "f("),
            [
                Some("&false"),
                Some("&Wake::Awake"),
                Some("&(port, up),"),
                Some("g(&read)"),
                None
            ]
        );
        let written_out = [
            "&true",
            "&false",
            "false",
            "&()",
            "()",
            "\"read\"",
            "&\"read\"",
            "7",
            "&0",
            "&Wakefulness::Awake",
            "Turn::Read",
            "&unread::SWIPE",
            "",
        ];
        for argument in written_out {
            assert!(
                is_written_out(argument),
                "`{argument}` passed for a binding"
            );
        }
        let bound = [
            "&read",
            "reading",
            "&left.open",
            "&(port, up)",
            "&hold.holder",
            "until",
            "&Wake::read()",
            "&stacks",
        ];
        for argument in bound {
            assert!(
                !is_written_out(argument),
                "`{argument}` taken for a literal"
            );
        }
        assert_eq!((written_out.len(), bound.len()), (13, 8));
    }

    fn fixture(tree: &str) -> Vec<(PathBuf, String)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../smix-error/tests/it/fixtures/source_tree")
            .join(tree);
        files(&root, "txt")
    }

    #[test]
    fn a_marker_in_no_file_is_said_to_be_missing() {
        let tree = fixture("once");
        let err = one_file_with(&tree, "fn absent_marker").expect_err("no file has it");
        assert!(err.contains("none of the 2 files"), "{err}");
    }

    #[test]
    fn a_marker_in_the_second_file_is_found_there() {
        let tree = fixture("once");
        let (path, _) = one_file_with(&tree, "fn the_marker").expect("one file has it");
        assert!(path.ends_with("sub/b.txt"), "{}", path.display());
    }

    #[test]
    fn a_marker_in_two_files_names_both() {
        let tree = fixture("twice");
        let err = one_file_with(&tree, "fn the_marker").expect_err("two files have it");
        assert!(
            err.contains("twice/a.txt") && err.contains("twice/b.txt"),
            "{err}"
        );
    }
}
