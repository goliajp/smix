//! A reading that differs from what was asked fails its command: exit 1,
//! `ok: false`, whose it is, and the value read beside the sentence.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{FAILING_DIFFERS, failed_result_of, json, ok, window};
use super::plain_runner::{Answer, runner};
use super::source_tree;
use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn a_window_size_that_differs_fails_and_says_what_it_read() {
    let m = machine("window-size-exit");
    let (port, _) = runner(&[("/window-size", window(false, 800, 600))], ok());
    // failed_result_of checks the exit code, the five keys and the exact
    // set of result keys
    let said = failed_result_of(
        &m,
        &["window-size", "800x600", "--platform", "android"],
        port,
    );
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["cause"], "device", "{said}");
    for key in ["lastReads", "misses", "allowedBy"] {
        assert!(said.get(key).is_none(), "{key}: {said}");
    }
}

/// A fill fails through its own failure and every other verb through its
/// result: two printers, one set of five keys.
#[test]
fn a_fill_and_a_result_that_differ_print_the_same_five_keys() {
    let m = machine("fill-and-result-differ");
    let (port, _) = runner(&[("/window-size", window(false, 800, 600))], ok());
    let resized = failed_result_of(
        &m,
        &["window-size", "800x600", "--platform", "android"],
        port,
    );
    let body = serde_json::json!({
        "ok": false, "error": "text_did_not_land", "readOutcome": "differs", "masked": false,
        "typedLength": 5, "heldText": "HELLO", "heldLength": 5, "beforeLength": 0,
        "identifiedBy": "node",
    });
    let (port, _) = runner(
        &[("/fill", json(body))],
        Answer::new("404 Not Found", "unexpected route"),
    );
    let p = port.to_string();
    let line = [
        "fill",
        "focused",
        "--text",
        "hello",
        "--platform",
        "ios",
        "--runner-port",
        &p,
        "--json",
    ];
    let out = smix(&m, &line)
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let filled = object(&out, "fill");
    let five = |said: &serde_json::Value| -> BTreeSet<String> {
        let keys = said.as_object().expect("an object").keys();
        keys.filter(|key| FAILING_DIFFERS.contains(&key.as_str()))
            .cloned()
            .collect()
    };
    assert_eq!(five(&filled), five(&resized));
    assert_eq!(five(&resized).len(), 5, "{resized}");
    for said in [&filled, &resized] {
        assert_eq!(said["ok"], false, "{said}");
        assert_eq!(said["readOutcome"], "differs", "{said}");
        assert!(!said["read"].is_null(), "{said}");
    }
    assert_eq!(filled["read"], "HELLO", "{filled}");
    assert!(resized["why"].is_string(), "{resized}");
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
