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
enum With {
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

struct Row {
    name: &'static str,
    /// What the row puts in its directory and the words after `authoring`.
    arrange: fn(&Path) -> Vec<String>,
    with: With,
    cause: &'static str,
    /// What the failure's message starts with.
    says: &'static str,
}

fn at(dir: &Path, name: &str) -> String {
    dir.join(name).to_str().expect("a utf-8 path").to_string()
}

fn write(dir: &Path, name: &str, content: &str) -> String {
    std::fs::write(dir.join(name), content).expect("a file is written");
    at(dir, name)
}

/// A file in a directory that is not there.
fn nowhere(dir: &Path) -> String {
    at(&dir.join("no-such-directory"), "out")
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|w| (*w).to_string()).collect()
}

const FLOW: &str = "appId: smix.authoring.test\n---\n- tapOn: go\n";
const TAP: &str = r#"[{"kind":"tap","selector":{"id":"go"},"timestampMs":1}]"#;
const FOCUSED: &str = r#"[{"kind":"tap","selector":{"focused":true},"timestampMs":1}]"#;

fn generate(input: &str, format: &str, output: &str) -> Vec<String> {
    words(&["generate", input, "--format", format, "--output", output])
}

fn propose(dir: &Path, flow: &str, output: &str) -> Vec<String> {
    let bundle = at(dir, "bundle");
    words(&["propose", flow, "--bundle-dir", &bundle, "--output", output])
}

fn capture_taps(output: &str) -> Vec<String> {
    words(&["capture-taps", "--duration-ms", "1", "--output", output])
}

const ROWS: [Row; 18] = [
    Row {
        name: "diff-tree: a baseline that is not there",
        arrange: |dir| words(&["diff-tree", &at(dir, "no-baseline.json")]),
        with: With::Screen,
        cause: "flow",
        says: "read baseline: ",
    },
    Row {
        name: "diff-tree: a baseline that is not a tree",
        arrange: |dir| words(&["diff-tree", &write(dir, "baseline.json", "not a tree")]),
        with: With::Screen,
        cause: "flow",
        says: "parse baseline: ",
    },
    Row {
        name: "sample-tree: a scaffold that cannot be written",
        arrange: |dir| {
            let out = nowhere(dir);
            words(&["sample-tree", &out, "--duration-ms", "1"])
        },
        with: With::Screen,
        cause: "host",
        says: "write ",
    },
    Row {
        name: "capture-tree: a tree that cannot be written",
        arrange: |dir| words(&["capture-tree", &nowhere(dir)]),
        with: With::Screen,
        cause: "host",
        says: "write ",
    },
    Row {
        name: "generate: a recording that is not there",
        arrange: |dir| generate(&at(dir, "no-actions.json"), "maestro", &at(dir, "out")),
        with: With::None,
        cause: "flow",
        says: "read ",
    },
    Row {
        name: "generate: a file that is not a recording",
        arrange: |dir| {
            let input = write(dir, "actions.json", "not json");
            generate(&input, "maestro", &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: "parse IRAction JSON: ",
    },
    Row {
        name: "generate: a recording of nothing, to maestro",
        arrange: |dir| {
            let input = write(dir, "actions.json", "[]");
            generate(&input, "maestro", &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: "generate maestro: RecorderError[empty-session]: ",
    },
    Row {
        name: "generate: a recording of nothing, to rust",
        arrange: |dir| {
            let input = write(dir, "actions.json", "[]");
            generate(&input, "rust", &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: "generate rust: RecorderError[empty-session]: ",
    },
    Row {
        name: "generate: a selector maestro cannot write, asked for as maestro",
        arrange: |dir| {
            let input = write(dir, "actions.json", FOCUSED);
            generate(&input, "maestro", &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: "generate maestro: RecorderError[malformed-action]: recorded tap uses a `focused`",
    },
    Row {
        name: "generate: a flow that cannot be written",
        arrange: |dir| {
            let input = write(dir, "actions.json", TAP);
            generate(&input, "maestro", &nowhere(dir))
        },
        with: With::None,
        cause: "host",
        says: "write ",
    },
    Row {
        name: "propose: a flow that is not there",
        arrange: |dir| propose(dir, &at(dir, "no-flow.yaml"), &at(dir, "out")),
        with: With::None,
        cause: "flow",
        says: "propose: ReadFlow(",
    },
    Row {
        name: "propose: a file that is not a flow",
        arrange: |dir| {
            let flow = write(dir, "flow.yaml", ": : not a flow\n- [");
            propose(dir, &flow, &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: "propose: ParseFlow(",
    },
    Row {
        name: "propose: no claude on this machine",
        arrange: |dir| propose(dir, &write(dir, "flow.yaml", FLOW), &at(dir, "out")),
        with: With::NoClaude,
        cause: "host",
        says: "propose: Propose(",
    },
    Row {
        name: "propose: an edit of a step the flow does not have",
        arrange: |dir| propose(dir, &write(dir, "flow.yaml", FLOW), &at(dir, "out")),
        with: With::ClaudeSays(r#"{"edits":[{"op":"reorderStep","from_index":9,"to_index":0}]}"#),
        cause: "host",
        says: "propose: Apply(",
    },
    Row {
        name: "propose: an amended flow that cannot be written",
        arrange: |dir| propose(dir, &write(dir, "flow.yaml", FLOW), &nowhere(dir)),
        with: With::ClaudeSays(r#"{"edits":[]}"#),
        cause: "host",
        says: "write ",
    },
    Row {
        name: "capture-taps: the runner recorded what is not an action",
        arrange: |dir| capture_taps(&at(dir, "out")),
        with: With::Recorded(r#"[{"kind":"no-such-kind"}]"#),
        cause: "smix",
        says: "parse IRAction JSON: ",
    },
    Row {
        name: "capture-taps: nothing was done while it recorded",
        arrange: |dir| capture_taps(&at(dir, "out")),
        with: With::Recorded("[]"),
        cause: "flow",
        says: "generate maestro: RecorderError[empty-session]: ",
    },
    Row {
        name: "capture-taps: a flow that cannot be written",
        arrange: |dir| capture_taps(&nowhere(dir)),
        with: With::Recorded(TAP),
        cause: "host",
        says: "write ",
    },
];

fn failed(row: &Row) -> serde_json::Value {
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
    object(&out, row.name)
}

#[test]
fn an_authoring_command_that_fails_says_whose_failure_it_is() {
    let mut driven = 0;
    // every row is driven before any is judged: one run reads them all
    let mut wrong = Vec::new();
    for row in &ROWS {
        let failure = failed(row);
        let message = failure["message"].as_str().unwrap_or_default();
        if failure["ok"] != false || !message.starts_with(row.says) || failure["cause"] != row.cause
        {
            wrong.push(format!(
                "{}: wanted {} and {:?}, got {failure}",
                row.name, row.cause, row.says
            ));
        }
        driven += 1;
    }
    assert_eq!(wrong, Vec::<String>::new());
    assert_eq!(driven, ROWS.len());
    assert_eq!(driven, 18);
}
