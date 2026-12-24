use super::{commands, leaves, matrix, shipped};
use smix_sdk::device_control::{
    ACTION_PLATFORMS, Availability, COMMAND_PLATFORMS, RUNNER_PLATFORMS, VERB_PLATFORMS, VerbCell,
};
use std::path::{Path, PathBuf};

fn guides() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ai-guide")
}

/// Compare a page with the committed one, or write it where asked.
fn hold(name: &str, page: &str) {
    if let Some(dir) = std::env::var_os("SMIX_REFERENCE_TO") {
        std::fs::write(Path::new(&dir).join(name), page).expect("the page is written");
        return;
    }
    let committed = std::fs::read_to_string(guides().join(name)).unwrap_or_default();
    let at = committed
        .lines()
        .zip(page.lines())
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| committed.lines().count().min(page.lines().count()));
    assert!(
        committed == page,
        "docs/ai-guide/{name} is not what the code says, from line {}:\n  page: {:?}\n  code: {:?}\nrun {}",
        at + 1,
        committed.lines().nth(at),
        page.lines().nth(at),
        super::WRITTEN_BY
    );
}

#[test]
fn the_command_page_is_what_the_code_says() {
    hold("cli-reference.md", &commands::page(&shipped()));
}

#[test]
fn the_matrix_page_is_what_the_code_says() {
    hold("capability-matrix.md", &matrix::page());
}

/// The sections of the command page, by command, with their lines.
fn sections(page: &str) -> Vec<(&str, Vec<&str>)> {
    let mut found: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in page.lines() {
        if let Some(name) = line.strip_prefix("### `smix ") {
            found.push((name.trim_end_matches('`'), Vec::new()));
        } else if line.starts_with("## ") {
            found.push(("", Vec::new()));
        } else if let Some((_, lines)) = found.last_mut() {
            lines.push(line);
        }
    }
    found.retain(|(name, _)| !name.is_empty());
    found
}

#[test]
fn every_leaf_command_has_one_section_with_its_arguments() {
    let cli = shipped();
    let leaves = leaves(&cli);
    assert_eq!(
        leaves.len() - crate::outcome::NO_JSON.len(),
        97,
        "commands that take --json"
    );
    let page = commands::page(&cli);
    let mut sections = sections(&page);
    sections.sort_by_key(|(name, _)| *name);
    let named: Vec<&str> = sections.iter().map(|(name, _)| *name).collect();
    let paths: Vec<&str> = leaves.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(named, paths);

    let mut arguments = 0;
    for ((path, cmd), (_, lines)) in leaves.iter().zip(&sections) {
        let rows: Vec<&&str> = lines.iter().filter(|l| l.starts_with("| `")).collect();
        let written: Vec<&str> = rows
            .iter()
            .filter_map(|l| l.strip_prefix("| `")?.split('`').next())
            .collect();
        let taken: Vec<String> = commands::own_arguments(cmd)
            .map(commands::spelled)
            .collect();
        assert_eq!(written, taken, "the arguments of `smix {path}`");
        for row in rows {
            let said = row.trim_end_matches(" |").rsplit(" | ").next();
            assert!(
                said.is_some_and(|s| !s.trim().is_empty() && s != "—"),
                "`smix {path}` does not describe {row}"
            );
            arguments += 1;
        }
    }
    assert_eq!(arguments, 484);
}

#[test]
fn a_command_without_json_says_why_in_its_section() {
    let page = commands::page(&shipped());
    let mut said: Vec<&str> = Vec::new();
    for (name, lines) in sections(&page) {
        for line in lines {
            if let Some(why) = line.strip_prefix("No --json:") {
                assert!(!why.trim().is_empty(), "`smix {name}` gives no reason");
                said.push(name);
            }
        }
    }
    said.sort_unstable();
    assert_eq!(said, crate::outcome::NO_JSON);
}

/// The rows of the matrix page's tables of cells, in order.
fn matrix_rows(page: &str) -> Vec<Vec<&str>> {
    let mut found = Vec::new();
    let mut cells = false;
    for line in page.lines() {
        if line.contains("| Command | MCP tool |") {
            cells = true;
        } else if !line.starts_with('|') {
            cells = false;
        } else if cells && line.starts_with("| `") {
            found.push(line.trim_matches('|').split(" | ").map(str::trim).collect());
        }
    }
    found
}

fn word(cell: &Availability) -> String {
    match cell {
        Availability::Works => "works".to_string(),
        Availability::RefusedByName { rule, .. } => format!("refused: `{}`", rule.name()),
    }
}

#[test]
fn the_matrix_has_the_tables_cells_and_no_others() {
    let page = matrix::page();
    let rows = matrix_rows(&page);
    let by_kind = ACTION_PLATFORMS
        .iter()
        .chain(COMMAND_PLATFORMS)
        .chain(RUNNER_PLATFORMS);
    let mut expected: Vec<Vec<String>> = by_kind
        .map(|(name, cells)| {
            let mut row = vec![format!("`{name}`")];
            row.extend(cells.iter().map(word));
            row
        })
        .collect();
    for (name, cells) in VERB_PLATFORMS {
        let mut row = vec![format!("`{name}`")];
        row.extend(cells.iter().map(|cell| match cell {
            VerbCell::Measured(cell) => word(cell),
            VerbCell::NotMeasured => "unknown".to_string(),
        }));
        expected.push(row);
    }
    assert_eq!(rows.len(), expected.len());
    let mut conditions = 0;
    for (row, expected) in rows.iter().zip(&expected) {
        assert_eq!(row[0], expected[0]);
        assert_eq!(row.len() - 3, expected.len() - 1, "{row:?}");
        for (said, wanted) in row[3..].iter().zip(&expected[1..]) {
            if wanted == "works" && said.starts_with("works on ") {
                conditions += 1;
            } else {
                assert_eq!(said, wanted, "{row:?}");
            }
        }
    }
    assert_eq!(conditions, 1, "cells that work on a condition");
    assert!(rows.iter().any(|r| r[0] == "`press_key_combo`"
        && r[3] == "works on a simulator with `smix sim settings hardware-keyboard=on`"));
}

#[test]
fn every_command_the_matrix_names_exists_and_every_tool_is_read() {
    let cli = shipped();
    let paths: Vec<String> = leaves(&cli).into_iter().map(|(path, _)| path).collect();
    let tools = matrix::tools();
    assert_eq!(tools.len(), 24, "{tools:?}");
    let verbs: Vec<&str> = matrix::VERB_COMMANDS
        .iter()
        .map(|(verb, _)| *verb)
        .collect();
    let rows: Vec<&str> = VERB_PLATFORMS.iter().map(|(verb, _)| *verb).collect();
    assert_eq!(verbs, rows);
    let named = matrix::VERB_COMMANDS
        .iter()
        .filter_map(|(_, command)| *command);
    let mut walked = 0;
    for command in named.chain(tools.iter().map(|(command, _)| command.as_str())) {
        let (path, flag) = match command.split_once(" --") {
            Some((path, flag)) => (path, Some(flag)),
            None => (command, None),
        };
        assert!(paths.iter().any(|p| p == path), "no `smix {command}`");
        if let Some(flag) = flag {
            let leaves = leaves(&cli);
            let (_, cmd) = leaves.iter().find(|(p, _)| p == path).expect("just found");
            assert!(
                cmd.get_arguments().any(|a| a.get_long() == Some(flag)),
                "no `smix {command}`"
            );
        }
        walked += 1;
    }
    assert_eq!(walked, 33);
}
