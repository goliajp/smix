//! `SMIX_TAP_OCR_POLL_MS` is no longer read. A run started with it set says
//! so once on stderr, however many subflows, attempts and flow files it runs
//! and however it ends; each flow that passes lists it in its `warnings`.

use super::a_26_spelling_is_refused_by_name::walk;
use super::a_chain_hit_is_said_the_same_everywhere::{ios_runner, landed, said, screen, stderr};
use super::a_device_change_is_read_back::Host;
use serde_json::Value;
use std::path::Path;
use std::process::Output;

const NAME: &str = "SMIX_TAP_OCR_POLL_MS";
const SENTENCE: &str = "SMIX_TAP_OCR_POLL_MS is set and no longer has any effect: ";
const SUBFLOW: &str = "appId: jp.example.app\n---\n- tapOn: { id: ok }\n";

/// `smix run --json` of a `runFlow` of a file that holds one tap, then a tap
/// on `last`; the variable is `set` or taken away. The `runFlow` has a
/// condition because one without is read in place, its steps the flow's own.
fn run(tag: &str, last: &str, set: Option<&str>) -> Output {
    run_with(tag, last, set, 1, &[])
}

/// [`run`] of the flow named `files` times, with `extra` arguments.
fn run_with(tag: &str, last: &str, set: Option<&str>, files: usize, extra: &[&str]) -> Output {
    let host = Host::new(tag);
    let flow = format!(
        "appId: jp.example.app\n---\n- runFlow: {{ when: {{ visible: {{ id: ok }} }}, file: sub.yaml }}\n- tapOn: {{ id: {last} }}\n"
    );
    std::fs::write(host.at("flow.yaml"), flow).expect("write the flow");
    std::fs::write(host.at("sub.yaml"), SUBFLOW).expect("write the subflow");
    let (port, _) = ios_runner(vec![screen(&["ok"])], vec![landed("ok")]);
    let port = port.to_string();
    let flow = host.at("flow.yaml");
    let mut line = vec!["run", "--platform", "ios", "--runner-port", &port, "--json"];
    line.extend(extra);
    line.extend(vec![flow.as_str(); files]);
    let mut command = host.command(&line);
    command.env_remove("SMIX_RUNNER_PORT");
    match set {
        Some(value) => command.env(NAME, value),
        None => command.env_remove(NAME),
    };
    command.output().expect("smix runs")
}

/// How many of the result's warnings are the sentence.
fn warned(said: &Value) -> usize {
    let warnings = said["warnings"].as_array().expect("warnings");
    warnings
        .iter()
        .filter(|w| w.as_str().is_some_and(|w| w.starts_with(SENTENCE)))
        .count()
}

#[test]
fn a_run_that_passes_says_it_once_on_stderr_and_once_in_its_warnings() {
    let out = run("retired-passes", "ok", Some("9000"));
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "{err}");
    // the flow's two steps and the subflow's one
    assert_eq!(err.matches("→ ok (").count(), 3, "{err}");
    assert_eq!(err.matches(SENTENCE).count(), 1, "{err}");
    assert_eq!(warned(&said(&out)), 1, "{}", said(&out));
}

/// The result of a run that failed has no `warnings`, so stderr is the one
/// place that says it.
#[test]
fn a_run_that_fails_says_it_once_on_stderr() {
    let out = run("retired-fails", "nothing", Some("9000"));
    let err = stderr(&out);
    assert_ne!(out.status.code(), Some(0), "{err}");
    assert_eq!(err.matches(SENTENCE).count(), 1, "{err}");
    let said = said(&out);
    assert_eq!(said["runOutcome"], "failure", "{said}");
    assert!(said.get("warnings").is_none(), "{said}");
}

#[test]
fn a_flow_tried_twice_says_it_once_on_stderr() {
    let out = run_with(
        "retired-retry",
        "nothing",
        Some("9000"),
        1,
        &["--retry", "2"],
    );
    let err = stderr(&out);
    assert_ne!(out.status.code(), Some(0), "{err}");
    let failed = err.matches("→ FAILED (").count();
    assert_eq!(failed, 2, "the flow was to be tried twice: {err}");
    assert_eq!(err.matches(SENTENCE).count(), 1, "{err}");
}

#[test]
fn two_flow_files_say_it_once_on_stderr_and_each_in_its_warnings() {
    let out = run_with("retired-two", "ok", Some("9000"), 2, &[]);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert_eq!(err.matches(SENTENCE).count(), 1, "{err}");
    let printed = String::from_utf8_lossy(&out.stdout);
    let flows: Vec<usize> = printed
        .lines()
        .map(|l| warned(&serde_json::from_str(l).expect("one object a line")))
        .collect();
    assert_eq!(flows, [1, 1], "{printed}");
}

#[test]
fn a_run_without_the_variable_says_nothing_of_it() {
    let out = run("retired-unset", "ok", None);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert_eq!(err.matches(NAME).count(), 0, "{err}");
    assert_eq!(warned(&said(&out)), 0, "{}", said(&out));
}

/// The name is in the product's source once, where the sentence is made: a
/// second place would be a read that gives it an effect again.
#[test]
fn the_name_is_in_the_source_once() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut read = 0;
    let mut named = Vec::new();
    for entry in std::fs::read_dir(crates).expect("the crates") {
        for file in walk(&entry.expect("an entry").path().join("src")) {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            read += 1;
            for _ in text.matches(NAME) {
                named.push(file.display().to_string());
            }
        }
    }
    assert!(read > 500, "{read} source files read");
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].ends_with("retired.rs"), "{named:?}");
}
