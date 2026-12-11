//! Where shipped code names the unknown cause.
//!
//! A failure says `cause: "unknown"` through `CliError::unjudged`, which
//! names the evidence it lacks. The file that defines that constructor is
//! the one place that may name the cause freely; every other place that
//! names it is listed here with its count, so a new one is read before it
//! lands.

use std::collections::BTreeMap;
use std::path::Path;

/// The text of a name split so that this file does not count as a place
/// that names it.
fn unknown() -> String {
    ["Cause", "Unknown"].join("::")
}

/// A file that is a test module of its own: a `tests.rs`, a file under a
/// `tests` directory, or one named for the tests it holds.
fn is_a_test_file(relative: &str) -> bool {
    relative
        .split('/')
        .any(|part| part == "tests" || part == "tests.rs" || part.ends_with("_tests.rs"))
}

/// Shipped files and how often each names the unknown cause.
fn named(dir: &Path, root: &Path, into: &mut BTreeMap<String, usize>, files: &mut usize) {
    for entry in std::fs::read_dir(dir).expect("the source directory lists") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            named(&path, root, into, files);
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .expect("under the root")
            .to_str()
            .expect("a utf-8 path")
            .to_string();
        if !relative.ends_with(".rs") || is_a_test_file(&relative) {
            continue;
        }
        *files += 1;
        let text = std::fs::read_to_string(&path).expect("a source file reads");
        let count = super::shipped::shipped(&text).matches(&unknown()).count();
        if count > 0 {
            into.insert(relative, count);
        }
    }
}

#[test]
fn the_unknown_cause_is_named_only_where_it_is_listed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = BTreeMap::new();
    let mut files = 0;
    named(&root, &root, &mut found, &mut files);
    assert!(files > 200, "only {files} source files were read");
    // the file that defines the constructor of an unjudged failure
    let constructor = "pub(crate) fn unjudged(";
    let defining: Vec<&String> = found
        .keys()
        .filter(|f| std::fs::read_to_string(root.join(f)).is_ok_and(|t| t.contains(constructor)))
        .collect();
    assert_eq!(defining, ["error.rs"], "where {constructor} is defined");
    found.remove("error.rs");
    let expected: BTreeMap<String, usize> = [
        // wait-for's timeout, printed with code TIMEOUT as the changelog says
        ("act/error.rs", 1),
        // a count of closes that each failed for a reason said on stderr
        ("cleanup_cmd.rs", 1),
        // a capture server's status, then two arms that send it to the
        // constructor
        ("cmd/capsule/whose.rs", 3),
        // runner up that failed, in the result it prints
        ("cmd/host_read_back/left.rs", 1),
        // smix cleanup --left-behind with a count of failures
        ("cmd/machine.rs", 1),
        // an arm that sends an unknown failure to the constructor
        ("cmd/runner/whose_ios.rs", 1),
        // the keyboard errors that read no state, and three arms that send
        // a tool's or a lock button's words to the constructor
        ("error/setting.rs", 4),
        // a node whose failed flow named no cause
        ("federation/merge.rs", 1),
        // a node that reached no step, in the flow report it is given
        ("federation/unstarted.rs", 1),
        // a finished result whose failure named no cause
        ("outcome.rs", 1),
        // an element on screen with no frame to hover inside
        ("hover_cmd.rs", 1),
        // simctl's or adb's own words for a push they refused
        ("push_cmd.rs", 1),
    ]
    .into_iter()
    .map(|(file, n)| (file.to_string(), n))
    .collect();
    assert_eq!(found, expected);
    // 17: the 16 of the files above as the base read them, and the one of
    // outcome.rs, read now that a test item in the middle of a file no
    // longer hides the code after it
    assert_eq!(found.values().sum::<usize>(), 17);
}
