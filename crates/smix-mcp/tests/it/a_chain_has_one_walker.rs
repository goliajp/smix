//! A `fallback` chain is walked by one walker, on every surface: the flow's
//! `tapOn` and the MCP tools call `smix_driver::chain::walked` and loop on
//! nothing of their own; how a chain ended is answered through one function
//! per kind of tool, and the name `chainHit` is spelled in one file.

use super::source_tree;
use super::tool_bodies::{code_only, tools};
use std::path::{Path, PathBuf};

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates")
        .to_path_buf()
}

fn read(rel: &str) -> String {
    let path = crates_dir().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `text` without its `#[cfg(test)] mod name { .. }` blocks, those whose
/// closing brace is at the start of a line.
fn without_test_blocks(text: &str) -> String {
    let mut out = String::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if line == "#[cfg(test)]" {
            while lines.peek().is_some_and(|l| l.starts_with("#[")) {
                lines.next();
            }
            if lines
                .peek()
                .is_some_and(|l| l.starts_with("mod ") && l.ends_with('{'))
            {
                lines.by_ref().find(|l| *l == "}");
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// `text` without `//` comments, strings kept: a `//` after an even number
/// of quotes on its line starts a comment.
fn without_comments(text: &str) -> String {
    text.lines()
        .map(|line| {
            let cut = line
                .match_indices("//")
                .map(|(at, _)| at)
                .find(|at| line[..*at].matches('"').count() % 2 == 0);
            cut.map_or(line, |at| &line[..at])
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The production source of every crate: test files and test blocks left
/// out, comments removed, strings kept; by path under `crates/`.
fn production() -> Vec<(String, String)> {
    let root = crates_dir();
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&root).expect("crates") {
        let src = entry.expect("a crate").path().join("src");
        if !src.is_dir() {
            continue;
        }
        for (path, text) in source_tree::files(&src, "rs") {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if name == "tests.rs" || name.ends_with("_tests.rs") {
                continue;
            }
            let rel = path.strip_prefix(&root).expect("under crates");
            let rel = rel.to_string_lossy().replace('\\', "/");
            out.push((rel, without_comments(&without_test_blocks(&text))));
        }
    }
    out.sort();
    out
}

#[test]
fn the_flow_and_the_tools_walk_a_chain_through_one_walker() {
    let tap = code_only(&read("smix-adapter-maestro/src/runtime/steps/tap.rs"));
    assert_eq!(tap.matches("chain::walked(").count(), 1);
    assert_eq!(tap.matches("Budget::new").count(), 0);

    let files = ["bounded.rs", "chain_actions.rs"];
    let mcp = source_tree::files(&crates_dir().join("smix-mcp/src"), "rs");
    assert!(mcp.len() > files.len(), "{} files", mcp.len());
    let mut code = String::new();
    let mut implementations = 0;
    for (path, text) in &mcp {
        let source = code_only(text);
        assert_eq!(
            source.matches("Budget::new").count(),
            0,
            "{}",
            path.display()
        );
        if files.iter().any(|f| path.ends_with(f)) {
            code.push_str(&source);
            implementations += 1;
        } else {
            for built in [
                "chain::walked(",
                "Failed::chain_missed(",
                "Failed::chain_failed(",
            ] {
                assert!(!source.contains(built), "{} builds {built}", path.display());
            }
        }
        if !path.ends_with("bounded.rs") {
            for built in ["Ended::Missed", "Ended::Failed"] {
                assert!(!source.contains(built), "{} builds {built}", path.display());
            }
        }
    }
    assert_eq!(implementations, files.len());
    // three walks that look for a layer; a chain's absence is decided where
    // every absence is, over the same layers
    assert_eq!(code.matches("chain::walked(").count(), 3);
    assert_eq!(code.matches("absence::wait_with(").count(), 1);
    assert_eq!(code.matches("Failed::chain_missed(").count(), 3);
    // a layer that failed, in each; a last point that did; and, where a touch
    // is sent, a layer whose screen did not hold the app at the last pass; and
    // a tap whose only layer on the screen was read in two places
    assert_eq!(code.matches("Failed::chain_failed(").count(), 7);
}

#[test]
fn each_tool_answers_a_chain_through_its_one_function() {
    let tools = tools();
    assert_eq!(tools.len(), 25, "{:?}", tools.keys().collect::<Vec<_>>());
    let tapping = ["smix_tap", "smix_tap_then_screenshot"];
    for (name, body) in &tools {
        let with_chain = usize::from(tapping.contains(&name.as_str()));
        assert_eq!(
            body.matches("tap_report::with_chain(").count(),
            with_chain,
            "{name}: tap_report::with_chain("
        );
        let seen = usize::from(name == "smix_assert_visible");
        assert_eq!(
            body.matches("chain_look::seen(").count(),
            seen,
            "{name}: chain_look::seen("
        );
    }
    for name in [
        "smix_tap",
        "smix_tap_then_screenshot",
        "smix_assert_visible",
    ] {
        assert_eq!(
            tools[name].matches("bounded::Failed::into_error").count(),
            1,
            "{name} answers its chain's failure through Failed::into_error once"
        );
    }
}

#[test]
fn a_run_lists_its_chains_in_four_places_and_the_name_is_spelled_once() {
    let files = production();
    assert!(files.len() > 100, "{} files walked", files.len());
    const REPORT: &str = "smix-adapter-maestro/src/entry/report.rs";
    const STOPPED: &str = "smix-adapter-maestro/src/entry/report/stopped.rs";
    let chain = "smix-driver/src/chain.rs";
    let mut walked = 0;
    for (rel, code) in &files {
        let listed = code.matches("chain::listed(").count();
        let expected = match rel.as_str() {
            REPORT => 3,
            STOPPED => 1,
            _ => 0,
        };
        if rel != chain {
            assert_eq!(listed, expected, "{rel}: chain::listed(");
        }
        walked +=
            usize::from(rel == REPORT || rel == STOPPED || rel == "smix-mcp/src/tap_report.rs");
    }
    assert_eq!(
        walked, 3,
        "report.rs, report/stopped.rs and tap_report.rs are among the files walked"
    );
    let spelling: Vec<&str> = files
        .iter()
        .filter(|(_, code)| code.contains("chainHit"))
        .map(|(rel, _)| rel.as_str())
        .collect();
    assert_eq!(spelling, [chain]);
}

/// The keys of what was read, `read` and `lastReads`, are spelled in one
/// place, the wire crate every surface shares, and no surface of the server
/// writes them or another spelling.
#[test]
fn the_server_spells_read_and_last_reads_once() {
    use smix_mcp::read_back::{LAST_READS, READ, ReadBack, differs_data};
    use smix_runner_wire::ReadValue;
    use smix_sdk::looked::Unverified;
    let mcp: Vec<(String, String)> = production()
        .into_iter()
        .filter(|(rel, _)| {
            rel.starts_with("smix-mcp/src/") || rel.starts_with("smix-runner-wire/src/")
        })
        .collect();
    assert!(mcp.len() > 20, "{} files walked", mcp.len());
    for (name, spelled) in [(READ, "\"read\""), (LAST_READS, "\"lastReads\"")] {
        assert_eq!(format!("\"{name}\""), spelled);
        let at: Vec<&str> = mcp
            .iter()
            .filter(|(_, code)| code.contains(spelled))
            .map(|(rel, _)| rel.as_str())
            .collect();
        assert_eq!(at, ["smix-runner-wire/src/read_outcome.rs"], "{spelled}");
        let (_, code) = &mcp[mcp
            .iter()
            .position(|(rel, _)| rel == at[0])
            .expect("walked")];
        assert_eq!(code.matches(spelled).count(), 1, "{spelled}");
    }
    for other in [
        "\"lastRead\"",
        "\"last_reads\"",
        "\"readValue\"",
        "\"read_value\"",
    ] {
        for (rel, code) in &mcp {
            assert!(!code.contains(other), "{rel} writes {other}");
        }
    }
    // each surface writes the key the constant spells
    let changing = ReadBack::from(Unverified::still_changing(
        "x",
        ReadValue::flag(true),
        ReadValue::flag(false),
    ));
    assert!(
        changing.fields().get(LAST_READS).is_some(),
        "{}",
        changing.fields()
    );
    let allowed = ReadBack::from(Unverified::differs_allowed_by(
        "SMIX_TAP_HIT_MISMATCH=warn",
        smix_sdk::Cause::App,
        ReadValue::flag(false),
        "x",
    ));
    assert!(allowed.fields().get(READ).is_some(), "{}", allowed.fields());
    let differs = ReadBack::differs(smix_sdk::Cause::App, ReadValue::flag(false), "x");
    let data = differs_data("smix_tap", &differs).expect("data");
    assert!(data.get(READ).is_some(), "{data}");
}
