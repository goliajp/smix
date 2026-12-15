//! A differing read appears in the result while the exit code stays zero.

use super::a_scope_is_taken_in_turn::machine;
use super::an_act_is_read_back::{ok, result_of, window};
use super::plain_runner::runner;
use super::source_tree;
use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn a_window_size_that_differs_still_exits_zero_and_says_it_differs() {
    let m = machine("window-size-exit");
    let (port, _) = runner(&[("/window-size", window(false, 800, 600))], ok());
    // result_of checks the exit code and exact set of result keys.
    let said = result_of(
        &m,
        &["window-size", "800x600", "--platform", "android"],
        port,
    );
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["readOutcome"], "differs", "{said}");
    for key in ["read", "lastReads", "misses"] {
        assert!(said.get(key).is_none(), "{key}: {said}");
    }
}

#[test]
fn a_result_that_prints_routes_its_exit_request_to_main_once() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = source_tree::files(&root, "rs");
    assert!(src.len() > 100, "only {} files read under src/", src.len());
    let mut exit_asked_files = BTreeSet::new();
    let mut print_asking_calls = Vec::new();
    let mut main_exit_calls = None;
    for (path, text) in &src {
        let inside = path.strip_prefix(&root).expect("under src/");
        // a test module kept in a file of its own is not production either
        if inside.file_name() == Some("tests.rs".as_ref()) {
            continue;
        }
        let production = text
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .expect("production source");
        if inside == Path::new("main.rs") {
            main_exit_calls = Some(production.matches("outcome::exit(").count());
        }
        if production.contains("EXIT_ASKED") {
            exit_asked_files.insert(inside);
        }
        print_asking_calls.extend(production.matches(".print_asking(").map(|_| inside));
    }
    assert_eq!(main_exit_calls, Some(1));
    assert_eq!(
        exit_asked_files,
        BTreeSet::from([Path::new("outcome.rs"), Path::new("outcome/result.rs")])
    );
    assert_eq!(print_asking_calls, [Path::new("outcome/result.rs")]);
}
