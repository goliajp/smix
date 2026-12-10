//! Exit 6 is read from a failure's sentence: it is 6 when the sentence
//! holds the words the runner client says a runner never answered in. The
//! words are a constant, and a sentence typed out again beside it would
//! read the same until the day one of the two was reworded.

use super::source_tree;
use std::path::Path;

/// The source that ships: no test directory, no bench, no inline test module.
fn shipped_source() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the workspace's crates directory");
    let mut out = Vec::new();
    for (path, body) in source_tree::files(crates, "rs") {
        let file = path.strip_prefix(crates).unwrap().display().to_string();
        let parts: Vec<&str> = file.split('/').collect();
        if parts.get(1) != Some(&"src") || parts.last().is_some_and(|n| *n == "tests.rs") {
            continue;
        }
        let prod = body.split("#[cfg(test)]").next().expect("a first part");
        out.push((file, prod.to_string()));
    }
    out
}

#[test]
fn the_words_for_a_runner_that_never_answered_are_typed_in_one_place() {
    let words = smix_runner_client::NEVER_ANSWERED;
    assert!(
        words.split(' ').count() >= 3,
        "too short to look for: {words}"
    );
    let source = shipped_source();
    // the walk met the workspace, not an empty directory
    assert!(source.len() > 500, "{} source files", source.len());
    let typed: Vec<(&str, usize)> = source
        .iter()
        .map(|(file, body)| (file.as_str(), body.matches(words).count()))
        .filter(|(_, times)| *times > 0)
        .collect();
    assert_eq!(
        typed,
        [("smix-runner-client/src/unanswered.rs", 1)],
        "`{words}` is typed out somewhere other than the constant: build the sentence \
         from `smix_runner_client::NEVER_ANSWERED`, which the exit code is read from"
    );
    // and the constant is what the sentences are built from
    let built: Vec<&str> = source
        .iter()
        .filter(|(_, body)| body.contains("NEVER_ANSWERED"))
        .map(|(file, _)| file.as_str())
        .collect();
    assert_eq!(
        built,
        [
            "smix-adapter-maestro/src/entry/prepare.rs",
            "smix-cli/src/runner_target/unanswered.rs",
            "smix-driver/src/lib.rs",
            "smix-runner-client/src/client/transport.rs",
            "smix-runner-client/src/lib.rs",
            "smix-runner-client/src/unanswered.rs",
            // a health probe that failed is said as unreachable only when
            // the runner never answered
            "smix-sdk/src/app/connect.rs",
        ]
    );
}
