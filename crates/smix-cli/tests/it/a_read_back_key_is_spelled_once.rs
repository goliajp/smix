//! A read-back is said under `readOutcome`, `read` and `lastReads`, spelled
//! once for every surface: a command's `--json`, the MCP server's result and
//! error data, and a flow's `--json` line, `run-summary.json` and each
//! step's record. A surface that spelled one of them again, or another way,
//! would print a key a consumer reading the other surfaces never looks for.

use super::a_chain_hit_is_said_the_same_everywhere::{landed, said, screen, stderr};
use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::machine;
use super::an_act_is_read_back::{failed_result_of, json, ok, window};
use super::plain_runner::runner;
use serde_json::{Value, json as value};
use smix_runner_wire::{LAST_READS, READ, READ_OUTCOME};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The spellings no production source writes: the three keys, which it
/// names by their constants, and the two a drift would most likely give.
const SPELLINGS: [&str; 5] = [
    "\"readOutcome\"",
    "\"read\"",
    "\"lastReads\"",
    "\"lastRead\"",
    "\"readValue\"",
];

/// A production `"read"` that is no read-back's key, how many lines of its
/// file hold one, and what it is.
const OTHER_READS: [(&str, usize, &str); 3] = [
    (
        "smix-cli/src/capsule/capture_http.rs",
        1,
        "the name of the operation that failed",
    ),
    (
        "smix-cli/src/capsule/state.rs",
        1,
        "the name of the operation that failed",
    ),
    (
        "smix-cli/src/outcome/result.rs",
        1,
        "`after.read`: where a setting written was read, not the value read",
    ),
];

/// The module a `mod name;` line in `file` declares.
fn child(file: &Path, name: &str) -> PathBuf {
    let stem = file.file_stem().and_then(|s| s.to_str()).expect("a name");
    let dir = file.parent().expect("a directory");
    let dir = if matches!(stem, "mod" | "lib" | "main") {
        dir.to_path_buf()
    } else {
        dir.join(stem)
    };
    dir.join(name)
}

/// What of `source` a build ships: no whole-line comment, no inline module
/// under `#[cfg(test)]`; and the modules declared under `#[cfg(test)]` in a
/// file of their own, which a build does not ship either.
fn shipped(file: &Path, source: &str) -> (String, Vec<PathBuf>) {
    let mut kept = Vec::new();
    let mut tests = Vec::new();
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        if line != "#[cfg(test)]" {
            if !line.trim_start().starts_with("//") {
                kept.push(line);
            }
            continue;
        }
        let Some(next) = lines.next() else { break };
        let item = next
            .trim_start_matches("pub(crate) ")
            .trim_start_matches("pub(super) ");
        if let Some(name) = item.strip_prefix("mod ").and_then(|m| m.strip_suffix(';')) {
            tests.push(child(file, name));
        } else if item.starts_with("mod ") && item.ends_with(" {") {
            lines.by_ref().find(|line| *line == "}");
        } else {
            kept.push(next);
        }
    }
    (kept.join("\n"), tests)
}

/// How many lines of `code` hold each spelling.
fn spelled(code: &str) -> BTreeMap<&'static str, usize> {
    SPELLINGS
        .iter()
        .map(|s| (*s, code.lines().filter(|l| l.contains(s)).count()))
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// Each production file of `krate` that writes a spelling, with how many
/// lines of it hold each; and how many files were read.
fn written_in(krate: &str) -> (BTreeMap<String, BTreeMap<&'static str, usize>>, usize) {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/");
    let files = super::source_tree::files(&crates.join(krate).join("src"), "rs");
    let not_shipped: Vec<PathBuf> = files
        .iter()
        .flat_map(|(file, source)| shipped(file, source).1)
        .collect();
    let mut found = BTreeMap::new();
    let mut read = 0;
    for (file, source) in &files {
        let name = file.file_name().and_then(|n| n.to_str()).expect("a name");
        let test_file = name == "tests.rs"
            || name.ends_with("_tests.rs")
            || not_shipped
                .iter()
                .any(|t| file.starts_with(t) || file.with_extension("") == *t);
        let code = shipped(file, source).0;
        if test_file {
            continue;
        }
        read += 1;
        let at = file.strip_prefix(crates).expect("under crates/");
        let words = spelled(&code);
        if !words.is_empty() {
            found.insert(at.display().to_string(), words);
        }
    }
    (found, read)
}

fn production_spellings(krate: &str, at_least: usize) -> BTreeMap<String, BTreeMap<&str, usize>> {
    let (found, read) = written_in(krate);
    assert!(read >= at_least, "only {read} files of {krate} were read");
    found
}

#[test]
fn what_is_shipped_is_told_from_test_code() {
    let file = Path::new("crates/x/src/outcome.rs");
    let source = "use a;\n#[cfg(test)]\npub(crate) mod held;\n// \"read\" in prose\n\
        let k = \"readOutcome\";\n#[cfg(test)]\nmod tests {\n    \"lastReads\";\n}\nlater(\"read\");\n";
    let (code, tests) = shipped(file, source);
    assert_eq!(tests, [Path::new("crates/x/src/outcome/held")]);
    assert_eq!(
        spelled(&code),
        BTreeMap::from([("\"readOutcome\"", 1), ("\"read\"", 1)])
    );
    // one planted spelling of a drift is found
    let planted = shipped(file, "entry[\"lastRead\"] = json!(reads);\n").0;
    assert_eq!(spelled(&planted), BTreeMap::from([("\"lastRead\"", 1)]));
}

#[test]
fn the_cli_writes_no_read_back_key_of_its_own() {
    let found = production_spellings("smix-cli", 250);
    let want: BTreeMap<String, BTreeMap<&str, usize>> = OTHER_READS
        .iter()
        .map(|(file, lines, why)| {
            assert!(!why.is_empty());
            (file.to_string(), BTreeMap::from([("\"read\"", *lines)]))
        })
        .collect();
    assert_eq!(found, want);
}

#[test]
fn the_flow_and_the_mcp_server_write_no_read_back_key_of_their_own() {
    assert_eq!(
        production_spellings("smix-adapter-maestro", 90),
        BTreeMap::new()
    );
    assert_eq!(production_spellings("smix-mcp", 20), BTreeMap::new());
}

/// A command whose reading differs prints the outcome and the value
/// read under the shared names.
#[test]
fn a_command_that_read_otherwise_says_so_under_the_shared_names() {
    let m = machine("read-back-names");
    let (port, _) = runner(&[("/window-size", window(false, 800, 600))], ok());
    let said = failed_result_of(
        &m,
        &["window-size", "800x600", "--platform", "android"],
        port,
    );
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said[READ_OUTCOME], "differs", "{said}");
    assert!(said.get(READ).is_some_and(|read| !read.is_null()), "{said}");
    assert!(said.get(LAST_READS).is_none(), "{said}");
}

/// What a typing step said about its read, wherever a surface put it.
fn read_keys(entry: &Value) -> BTreeSet<&'static str> {
    [READ_OUTCOME, READ, LAST_READS]
        .into_iter()
        .filter(|key| entry.get(key).is_some())
        .collect()
}

/// A flow whose first typing reads a field still changing and whose
/// second reads other text says both under the shared names, in the
/// `--json` line, in `run-summary.json` and in each step's record.
#[test]
fn a_flow_says_its_typing_reads_under_the_shared_names_on_every_surface() {
    let changing = value!({
        "ok": true, "readOutcome": "unread", "unreadBecause": "still_changing", "focusJudged": "in",
        "masked": false, "previousText": "ab", "previousLength": 2,
        "heldText": "abc", "heldLength": 3,
    });
    let differs = value!({
        "ok": false, "error": "text_did_not_land", "readOutcome": "differs", "focusJudged": "in", "masked": false,
        "typedLength": 5, "heldText": "HELLO", "heldLength": 5, "beforeLength": 0,
        "identifiedBy": "node",
    });
    let health = value!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") });
    let session = value!({ "sessionId": "S1", "activatedOnce": true });
    let paths = [
        ("/health", json(health)),
        ("/session/open", json(session)),
        ("/tree", screen(&["email"])),
        ("/tap-at-norm-coord", landed("email")),
        ("/fill", json(changing)),
        ("/fill", json(differs)),
    ];
    let (port, _) = runner(&paths, ok());
    let host = Host::new("read-back-names-flow");
    let (port, path, debug) = (port.to_string(), host.at("flow.yaml"), host.at("debug"));
    let flow = "appId: jp.example.app\n---\n\
        - inputText: { id: email, text: abc }\n\
        - inputText: { id: email, text: hello }\n";
    std::fs::write(&path, flow).expect("write the flow");
    let line = [
        "run",
        "--platform",
        "ios",
        "--runner-port",
        &port,
        "--json",
        "--debug-output",
        &debug,
        &path,
    ];
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(3), "{}", stderr(&out));
    let text =
        |name: &str| std::fs::read_to_string(host.dir.path().join("debug").join(name)).expect(name);
    let printed = String::from_utf8(out.stdout.clone()).expect("text");
    let (summary, first, second) = (
        text("run-summary.json"),
        text("step-1-inputtext.json"),
        text("step-2-inputtext.json"),
    );
    for written in [&printed, &summary, &first, &second] {
        for drift in ["\"lastRead\"", "\"readValue\""] {
            assert!(!written.contains(drift), "{drift}: {written}");
        }
    }
    let parse = |text: &str| serde_json::from_str::<Value>(text).expect("json");
    let (line, summary) = (said(&out), parse(&summary));
    let (first, second) = (parse(&first), parse(&second));
    let still_changing = BTreeSet::from([READ_OUTCOME, LAST_READS]);
    let differs = BTreeSet::from([READ_OUTCOME, READ]);
    let surfaces = [
        (
            "--json, step 1",
            &line["timing"]["steps"][0],
            &still_changing,
        ),
        ("--json, the failure", &line["failure"]["typed"], &differs),
        (
            "run-summary.json, step 1",
            &summary["timing"]["steps"][0],
            &still_changing,
        ),
        ("step 1's record", &first, &still_changing),
        (
            "step 2's record",
            &second["outcome"]["failed"]["typed"],
            &differs,
        ),
    ];
    for (surface, entry, keys) in surfaces {
        assert_eq!(read_keys(entry), *keys, "{surface}: {entry}");
        if keys.contains(LAST_READS) {
            assert_eq!(entry[READ_OUTCOME], "unread", "{surface}: {entry}");
            assert_eq!(
                entry[LAST_READS],
                value!(["ab", "abc"]),
                "{surface}: {entry}"
            );
        } else {
            assert_eq!(entry[READ_OUTCOME], "differs", "{surface}: {entry}");
            assert_eq!(entry[READ], "HELLO", "{surface}: {entry}");
        }
    }
    assert_eq!(surfaces.len(), 5);
}
