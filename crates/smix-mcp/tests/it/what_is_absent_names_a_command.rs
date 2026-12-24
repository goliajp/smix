//! The guide's table of what is not a tool: each row says which command or
//! flow does it, and nothing in it is a tool of the server.

use super::server::Server;
use std::collections::BTreeSet;
use std::path::Path;

const GUIDE: &str = include_str!("../../../../docs/ai-guide/11-mcp.md");
/// Written from the command line's own definition, and held to it there.
const COMMANDS: &str = include_str!("../../../../docs/ai-guide/cli-reference.md");

/// The rows of the table, their two cells.
fn absent() -> Vec<(&'static str, &'static str)> {
    let section = GUIDE
        .split_once("\n## What is deliberately absent\n")
        .expect("the guide has the section")
        .1;
    let section = section.split("\n## ").next().expect("a section");
    section
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .map(|line| {
            let mut cells = line.trim_matches('|').split('|').map(str::trim);
            let row = (
                cells.next().expect("what is absent"),
                cells.next().expect("what does it"),
            );
            assert_eq!(cells.next(), None, "{line}");
            row
        })
        .collect()
}

/// The code spans of a cell.
fn spans(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

/// The longest command a span starts with, `None` when it starts with none.
fn command<'a>(span: &str, commands: &BTreeSet<&'a str>) -> Option<&'a str> {
    commands
        .iter()
        .filter(|c| span == **c || span.starts_with(&format!("{c} ")))
        .max_by_key(|c| c.len())
        .copied()
}

/// The commands the tools are, from the line above each tool.
fn commands_of_tools() -> BTreeSet<String> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    super::source_tree::files(&src, "rs")
        .iter()
        .flat_map(|(_, text)| text.lines())
        .filter_map(|line| line.trim().strip_prefix("/// CLI: "))
        .filter(|command| command.starts_with("smix "))
        .map(|command| command.split(" <").next().expect("a command").to_string())
        .collect()
}

#[test]
fn every_row_names_a_command_there_is_and_no_tool_there_is() {
    let commands: BTreeSet<&str> = COMMANDS
        .lines()
        .filter_map(|line| line.strip_prefix("### `"))
        .filter_map(|line| line.strip_suffix('`'))
        .collect();
    assert!(commands.len() > 80, "{} commands read", commands.len());
    let tools: BTreeSet<String> = Server::initialized()
        .listed()
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name").to_string())
        .collect();
    assert!(tools.contains("smix_open_url"), "{tools:?}");
    let done_by_tools = commands_of_tools();
    assert!(
        done_by_tools.contains("smix sim openurl"),
        "{done_by_tools:?}"
    );

    let rows = absent();
    assert_eq!(rows.len(), 17, "{rows:#?}");
    let mut named = 0;
    for (what, instead) in rows {
        let there: Vec<&str> = spans(instead)
            .into_iter()
            .filter(|span| span.starts_with("smix "))
            .map(|span| {
                command(span, &commands).unwrap_or_else(|| panic!("{what}: no command `{span}`"))
            })
            .collect();
        assert!(!there.is_empty(), "{what}: names no command: {instead}");
        for command in there {
            assert!(
                !done_by_tools.contains(command),
                "{what}: `{command}` is a tool's"
            );
        }
        for word in what.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if word.starts_with("smix_") {
                assert!(!tools.contains(word), "{word} is a tool");
                named += 1;
            }
        }
    }
    assert_eq!(named, 3, "tools named as not there yet");
}
