//! An `authoring` command that fails says whose failure it is: a file the
//! caller named to be read and what stands in it are the caller's, a file
//! that cannot be written and a local tool that does not start are the
//! host's, and what a runner recorded that smix cannot read is smix's.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{android_runner, android_screen, json, ok};
use serde_json::json as value;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// What stands in for the runner or the local `claude` in a row.
#[derive(Clone, Copy)]
pub(super) enum With {
    None,
    /// A runner whose screen has nothing on it.
    Screen,
    /// A runner whose recording starts and holds these events when stopped.
    Recorded(&'static str),
    /// No `claude` anywhere on `PATH`.
    NoClaude,
    /// A `claude` first on `PATH` that prints this and exits 0.
    ClaudeSays(&'static str),
}

pub(super) struct Row {
    pub(super) name: &'static str,
    /// What the row puts in its directory and the words after `authoring`.
    pub(super) arrange: fn(&Path) -> Vec<String>,
    pub(super) with: With,
    pub(super) cause: &'static str,
    /// The whole message of the failure, given the row's directory.
    pub(super) says: fn(&Path) -> String,
}

pub(super) fn at(dir: &Path, name: &str) -> String {
    dir.join(name).to_str().expect("a utf-8 path").to_string()
}

pub(super) fn write(dir: &Path, name: &str, content: &str) -> String {
    std::fs::write(dir.join(name), content).expect("a file is written");
    at(dir, name)
}

/// A file in a directory that is not there.
pub(super) fn nowhere(dir: &Path) -> String {
    at(&dir.join("no-such-directory"), "out")
}

/// What the system says when `path` is read and is not there.
pub(super) fn not_there(path: &str) -> std::io::Error {
    std::fs::read(path).expect_err("nothing is there")
}

/// The sentence of a file written into a directory that is not there.
pub(super) fn not_written(dir: &Path) -> String {
    let path = nowhere(dir);
    let e = std::fs::write(&path, b"").expect_err("its directory is not there");
    format!("write {path}: {e}")
}

pub(super) fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|w| (*w).to_string()).collect()
}

const TAP: &str = r#"[{"kind":"tap","selector":{"id":"go"},"timestampMs":1}]"#;
const FOCUSED: &str = r#"[{"kind":"tap","selector":{"focused":true},"timestampMs":1}]"#;
const NOT_AN_ACTION: &str = r#"[{"kind":"no-such-kind"}]"#;

fn generate(input: &str, format: &str, output: &str) -> Vec<String> {
    words(&["generate", input, "--format", format, "--output", output])
}

fn capture_taps(output: &str) -> Vec<String> {
    words(&["capture-taps", "--duration-ms", "1", "--output", output])
}

/// What serde says of `text` read as recorded actions.
fn not_actions(text: &str) -> String {
    let e = serde_json::from_str::<Vec<smix_recorder::IRAction>>(text).expect_err("no actions");
    format!("parse IRAction JSON: {e}")
}

const EMPTY: &str = "RecorderError[empty-session]: cannot emit";

const ROWS: [Row; 13] = [
    Row {
        name: "diff-tree: a baseline that is not there",
        arrange: |dir| words(&["diff-tree", &at(dir, "no-baseline.json")]),
        with: With::Screen,
        cause: "flow",
        says: |dir| format!("read baseline: {}", not_there(&at(dir, "no-baseline.json"))),
    },
    Row {
        name: "diff-tree: a baseline that is not a tree",
        arrange: |dir| words(&["diff-tree", &write(dir, "baseline.json", "not a tree")]),
        with: With::Screen,
        cause: "flow",
        says: |_| {
            let e = serde_json::from_str::<smix_screen::A11yNode>("not a tree").expect_err("no");
            format!("parse baseline: {e}")
        },
    },
    Row {
        name: "sample-tree: a scaffold that cannot be written",
        arrange: |dir| {
            let out = nowhere(dir);
            words(&["sample-tree", &out, "--duration-ms", "1"])
        },
        with: With::Screen,
        cause: "host",
        says: not_written,
    },
    Row {
        name: "capture-tree: a tree that cannot be written",
        arrange: |dir| words(&["capture-tree", &nowhere(dir)]),
        with: With::Screen,
        cause: "host",
        says: not_written,
    },
    Row {
        name: "generate: a recording that is not there",
        arrange: |dir| generate(&at(dir, "no-actions.json"), "maestro", &at(dir, "out")),
        with: With::None,
        cause: "flow",
        says: |dir| {
            let input = at(dir, "no-actions.json");
            format!("read {input}: {}", not_there(&input))
        },
    },
    Row {
        name: "generate: a file that is not a recording",
        arrange: |dir| {
            let input = write(dir, "actions.json", "not json");
            generate(&input, "maestro", &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: |_| not_actions("not json"),
    },
    Row {
        name: "generate: a recording of nothing, to maestro",
        arrange: |dir| {
            let input = write(dir, "actions.json", "[]");
            generate(&input, "maestro", &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: |_| format!("generate maestro: {EMPTY} maestro yaml from zero actions"),
    },
    Row {
        name: "generate: a recording of nothing, to rust",
        arrange: |dir| {
            let input = write(dir, "actions.json", "[]");
            generate(&input, "rust", &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: |_| format!("generate rust: {EMPTY} Rust source from zero actions"),
    },
    Row {
        name: "generate: a selector maestro cannot write, asked for as maestro",
        arrange: |dir| {
            let input = write(dir, "actions.json", FOCUSED);
            generate(&input, "maestro", &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: |_| {
            "generate maestro: RecorderError[malformed-action]: recorded tap uses a `focused` \
                 selector, which maestro yaml cannot express; generate Rust instead"
                .into()
        },
    },
    Row {
        name: "generate: a flow that cannot be written",
        arrange: |dir| {
            let input = write(dir, "actions.json", TAP);
            generate(&input, "maestro", &nowhere(dir))
        },
        with: With::None,
        cause: "host",
        says: not_written,
    },
    Row {
        name: "capture-taps: the runner recorded what is not an action",
        arrange: |dir| capture_taps(&at(dir, "out")),
        with: With::Recorded(NOT_AN_ACTION),
        cause: "smix",
        says: |_| not_actions(NOT_AN_ACTION),
    },
    Row {
        name: "capture-taps: nothing was done while it recorded",
        arrange: |dir| capture_taps(&at(dir, "out")),
        with: With::Recorded("[]"),
        cause: "flow",
        says: |_| format!("generate maestro: {EMPTY} maestro yaml from zero actions"),
    },
    Row {
        name: "capture-taps: a flow that cannot be written",
        arrange: |dir| capture_taps(&nowhere(dir)),
        with: With::Recorded(TAP),
        cause: "host",
        says: not_written,
    },
];

/// The failure a row ends in, and the message it should have.
fn failed(row: &Row) -> (serde_json::Value, String) {
    let m = machine("authoring-whose");
    let mut line = vec!["authoring".to_string()];
    line.extend((row.arrange)(&m));
    let port = match row.with {
        With::None | With::NoClaude | With::ClaudeSays(_) => None,
        With::Screen => Some(android_runner(&[("/tree", android_screen(value!([])))]).0),
        With::Recorded(events) => {
            let events: serde_json::Value = serde_json::from_str(events).expect("events");
            let stopped = json(value!({ "events": events }));
            Some(android_runner(&[("/record/start", ok()), ("/record/stop", stopped)]).0)
        }
    };
    if let Some(port) = port {
        line.extend(["--runner-port".to_string(), port.to_string()]);
    }
    line.push("--json".into());
    let line: Vec<&str> = line.iter().map(String::as_str).collect();
    let mut command = smix(&m, &line);
    command
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_SIMS_JSON");
    let tools = m.join("tools");
    std::fs::create_dir(&tools).expect("a directory for tools");
    match row.with {
        With::None | With::Screen | With::Recorded(_) => {}
        With::NoClaude => {
            command.env("PATH", &tools);
        }
        With::ClaudeSays(reply) => {
            let claude = tools.join("claude");
            std::fs::write(&claude, format!("#!/bin/sh\necho '{reply}'\n")).expect("a claude");
            std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755))
                .expect("it can run");
            let rest = std::env::var("PATH").expect("a PATH");
            command.env("PATH", format!("{}:{rest}", tools.display()));
        }
    }
    let out = command.output().expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}: {}", row.name, text(&out));
    (object(&out, row.name), (row.says)(&m))
}

/// How many rows were driven, and the ones that did not fail as written.
pub(super) fn wrong(rows: &[Row]) -> (usize, Vec<String>) {
    let mut driven = 0;
    // every row is driven before any is judged: one run reads them all
    let mut wrong = Vec::new();
    for row in rows {
        let (failure, says) = failed(row);
        if failure["ok"] != false
            || failure["message"] != says.as_str()
            || failure["cause"] != row.cause
        {
            wrong.push(format!(
                "{}: wanted {} and {says:?}, got {failure}",
                row.name, row.cause
            ));
        }
        driven += 1;
    }
    (driven, wrong)
}

#[test]
fn an_authoring_command_that_fails_says_whose_failure_it_is() {
    let (driven, wrong) = wrong(&ROWS);
    assert_eq!(wrong, Vec::<String>::new());
    assert_eq!(driven, ROWS.len());
    assert_eq!(driven, 13);
}
