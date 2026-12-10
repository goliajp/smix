//! `verified: true` is built in one place, from a value that was read.
//!
//! A result's `verified` was a variant any command could write, read or
//! not. It is now built by one constructor that is handed what was read
//! back, and a command names the variant only to match on it.
//!
//! What it is handed is checked as far as text goes: a literal, a unit or
//! a constant written out in the call is refused. A name is not followed
//! to what it was bound to, so the request itself, a value computed before
//! the change, a literal given a name first, or a verdict another crate
//! made of its own read all pass here; those are held by each command's
//! own tests of what it reads.

use super::source_tree;
use std::path::Path;

/// The file that builds the variant.
const BUILT_IN: &str = "outcome/verified.rs";

/// Places outside it that build a verified result from what they read.
/// The one in `emulator_away.rs` is the shutdown that ends an emulator by
/// its process: it is handed adb's list, read after the process table said
/// the process is gone.
const CALLS: usize = 62;

/// Places outside it that match on a verified result. Three of them are
/// the arms of one match in `cmd/host_read_back/forward.rs`: the host-side
/// result of `runner down` is taken to "not verified" when the ledger
/// still records a port forward or cannot be read, and passed on as it
/// was when no forward is left. They build no verified result. Two more
/// read one and build none: `woke` in `lock_cmd.rs`, and the walk over
/// every verdict in the tests of `sim_split/result.rs`. One more is the
/// walk over every health read in the tests of `cmd/host_read_back/runner.rs`,
/// which builds none either, and the arm of the match that holds the walk
/// over every verdict in `sim_split/result.rs` to every value.
const MATCHED: usize = 32;

/// A line of source with its comment taken off.
fn code(line: &str) -> &str {
    line.split("//").next().unwrap_or(line)
}

#[test]
fn a_verified_yes_is_built_only_by_the_constructor_that_takes_what_was_read() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = source_tree::files(&root, "rs");
    assert!(src.len() > 100, "only {} files read under src/", src.len());
    let (mut direct, mut written_out) = (Vec::new(), Vec::new());
    let (mut calls, mut matched, mut own) = (0, 0, None);
    for (path, text) in &src {
        let inside = path.strip_prefix(&root).expect("under src/");
        if inside == Path::new(BUILT_IN) {
            own = Some(text);
            continue;
        }
        let whole: String = text.lines().map(code).collect::<Vec<_>>().join("\n");
        for handed in source_tree::arguments_of(&whole, "Verified::read_as_asked(") {
            calls += 1;
            let handed = handed.unwrap_or_else(|| panic!("{}: a call is cut", inside.display()));
            if source_tree::is_written_out(handed) {
                written_out.push(format!("{}: `{handed}`", inside.display()));
            }
        }
        for (n, line) in text.lines().enumerate() {
            let line = code(line);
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
    assert!(
        written_out.is_empty(),
        "{} place(s) hand the constructor a value written out where it is passed, which \
         nothing read can be in:\n{}",
        written_out.len(),
        written_out.join("\n")
    );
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
