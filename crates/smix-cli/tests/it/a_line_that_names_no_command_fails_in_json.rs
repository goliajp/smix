//! A line that stops before any command, or goes wrong there, still fails
//! in an object when `--json` was typed.
//!
//! `smix --json` and `smix sim --json` exited 2 with nothing on stdout: a
//! caller that branches on `ok` and `cause` had nothing to branch on. The
//! object is the one every other usage error prints; its `verb` is the
//! group the words reached, and `null` when they reached none, since no
//! command was named and none is made up.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, run, text};
use super::an_act_refused_prints_the_failure_shape::FAILURE_KEYS;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Each line that names no command, and how far its words got.
fn lines() -> [(&'static [&'static str], Value); 4] {
    [
        (&[], Value::Null),
        (&["sim"], json!("sim")),
        (&["sim", "no-such"], json!("sim")),
        (&["--no-such"], Value::Null),
    ]
}

#[test]
fn with_json_each_prints_the_whole_failure_shape_and_exits_2() {
    let m = machine("no-command-json");
    // a failure that read no screen has the eleven and `windows`
    let whole: BTreeSet<&str> = FAILURE_KEYS.into_iter().chain(["windows"]).collect();
    let mut held = 0;
    for (words, verb) in lines() {
        let mut line = words.to_vec();
        line.push("--json");
        let out = run(&m, &line);
        assert_eq!(out.status.code(), Some(2), "smix {line:?}: {}", text(&out));
        let said = object(&out, &line.join(" "));
        let keys: BTreeSet<&str> = said
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, whole, "smix {line:?}: {said}");
        assert_eq!(said["ok"], false, "smix {line:?}: {said}");
        assert_eq!(said["cause"], "flow", "smix {line:?}: {said}");
        assert_eq!(said["verb"], verb, "smix {line:?}: {said}");
        assert!(
            said["message"].as_str().is_some_and(|w| !w.is_empty()),
            "smix {line:?}: {said}"
        );
        held += 1;
    }
    assert_eq!(held, 4);
}

#[test]
fn without_json_each_prints_nothing_on_stdout_and_exits_2() {
    let m = machine("no-command-text");
    let mut held = 0;
    for (words, _) in lines() {
        let out = run(&m, words);
        assert_eq!(out.status.code(), Some(2), "smix {words:?}: {}", text(&out));
        assert!(out.stdout.is_empty(), "smix {words:?}: {}", text(&out));
        assert!(!out.stderr.is_empty(), "smix {words:?} said nothing");
        held += 1;
    }
    assert_eq!(held, 4);
}
