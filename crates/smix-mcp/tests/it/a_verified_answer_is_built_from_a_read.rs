//! `verified: true` is answered only by the constructor that is handed
//! what was read.
//!
//! What it is handed is checked as far as text goes: a literal, a unit or
//! a constant written out in the call is refused. A name is not followed
//! to what it was bound to, so the request itself or a verdict another
//! crate made of its own read passes here.

use super::source_tree;
use super::tool_bodies::code_only;

/// Source files under `src/`, every directory of it read.
// 21 including timeout.rs, key_report.rs and bounded/chain_actions.rs
const FILES: usize = 21;
/// Calls of the constructor outside the file that defines it.
const CALLS: usize = 1;
/// Calls of it in that file, outside its tests.
const OWN_CALLS: usize = 6;

#[test]
fn a_verified_answer_is_built_only_from_a_value_that_was_read() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = source_tree::files(&src_dir, "rs");
    assert_eq!(src.len(), FILES, "source files read");
    let (mut calls, mut own_calls, mut own) = (0, 0, None);
    let mut written_out = Vec::new();
    for (path, text) in &src {
        let code = code_only(text);
        let is_own =
            path.strip_prefix(&src_dir).expect("under src/").to_str() == Some("read_back.rs");
        let production = if is_own {
            code.split("#[cfg(test)]").next().expect("the first part")
        } else {
            &code
        };
        for handed in source_tree::arguments_of(production, "::verified(") {
            if is_own {
                own_calls += 1;
            } else {
                calls += 1;
            }
            let handed = handed.unwrap_or_else(|| panic!("{}: a call is cut", path.display()));
            if source_tree::is_written_out(handed) {
                written_out.push(format!("{}: `{handed}`", path.display()));
            }
        }
        if is_own {
            own = Some(production.to_string());
        }
    }
    assert_eq!(calls, CALLS, "tools that answer verified: true themselves");
    assert_eq!(
        own_calls, OWN_CALLS,
        "read-backs that answer verified: true"
    );
    assert!(
        written_out.is_empty(),
        "{} place(s) hand the constructor a value written out where it is passed, which \
         nothing read can be in:\n{}",
        written_out.len(),
        written_out.join("\n")
    );
    let production = own.expect("src/read_back.rs");
    assert_eq!(
        production.matches("not_verified: None").count(),
        1,
        "read_back.rs constructs a matched read-back in one place"
    );
    assert_eq!(
        production.matches("pub not_verified:").count(),
        0,
        "the answer's fields can be written from outside read_back.rs"
    );
}
