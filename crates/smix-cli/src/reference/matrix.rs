//! `capability-matrix.md`: the platform tables, cell by cell.

use super::{WRITTEN_BY, cell};
use crate::outcome::device_kind_word;
use crate::sim_guard::{Row, sim_commands_of};
use smix_sdk::device_control::{
    ACTION_PLATFORMS, Availability, COMMAND_PLATFORMS, DeviceOs, RUNNER_PLATFORMS, VERB_PLATFORMS,
    VerbCell,
};
use smix_simctl::registry::DeviceKind;

/// The command that is each driving verb; `None` where no command is that
/// verb alone.
pub(super) const VERB_COMMANDS: &[(&str, Option<&str>)] = &[
    ("rotate_crown", Some("rotate-crown")),
    ("mouse", Some("hover")),
    ("set_window_size", Some("window-size")),
    ("window_bounds", Some("sim screenshot --window")),
    ("set_text", Some("fill --set-text")),
    ("press_key_combo", Some("press-key")),
    ("drag", Some("drag")),
    ("double_tap_at_norm_coord", None),
    ("long_press_at_norm_coord", Some("long-press")),
    ("swipe_once", None),
    ("swipe_at_norm_coord", Some("swipe")),
    ("find_text_by_ocr", None),
];

/// What a cell that works still asks for.
const ONLY_WHERE: &[(&str, DeviceOs, &str)] = &[(
    "press_key_combo",
    DeviceOs::Ios,
    "a simulator with `smix sim settings hardware-keyboard=on`",
)];

/// The MCP tool beside each command it answers for, from the `/// CLI:`
/// line above the tool.
pub(super) fn tools() -> Vec<(String, String)> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../smix-mcp/src");
    let mut files: Vec<_> = std::fs::read_dir(&src)
        .expect("smix-mcp has a src directory")
        .map(|e| e.expect("its entry reads").path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a source file reads");
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            let Some(command) = line.trim().strip_prefix("/// CLI: smix ") else {
                continue;
            };
            let tool = lines
                .by_ref()
                .find_map(|l| l.trim().strip_prefix("async fn "))
                .and_then(|l| l.split('(').next())
                .expect("a tool follows its CLI line");
            // the page names the command, not what it is given
            let named: Vec<&str> = command.split(' ').filter(|w| !w.starts_with('<')).collect();
            found.push((named.join(" "), tool.to_string()));
        }
    }
    found
}

pub(super) fn page() -> String {
    let tools = tools();
    let mut out = format!(
        "# Capability matrix\n\n\
         <!-- written by `{WRITTEN_BY}`; an edit by hand is undone -->\n\n\
         > What smix can do on each kind of device, from the tables the commands,\n\
         > the flow steps, the Rust SDK and the MCP tools refuse by. A refused cell\n\
         > names its rule; the sentence smix prints is under the table.\n\n\
         A cell says what the code does. It is not a record of a run on hardware.\n\n\
         The Swift, Kotlin and TypeScript bindings talk to a runner by its port and\n\
         do not read these tables: what such a call meets is the runner's own answer.\n\
         The MCP tools drive an iOS simulator, an Android emulator or an Android phone.\n"
    );
    let kinds = DeviceKind::ALL.map(device_kind_word);
    out.push_str(&section(
        "Actions on a device",
        "Rows are methods of `DeviceControl` in the Rust SDK. A dash under Command\nmeans no `smix sim` command is that method alone.",
        "Method",
        &kinds,
        ACTION_PLATFORMS
            .iter()
            .map(|(name, cells)| {
                let commands = sim_commands_of(Row::Action(name));
                let commands = commands.iter().map(|c| format!("sim {c}")).collect();
                (*name, commands, cells.iter().map(of_kind).collect())
            })
            .collect(),
        &tools,
    ));
    out.push_str(&section(
        "Commands on a device",
        "Rows are what `smix sim` does to a device beside those methods.",
        "Row",
        &kinds,
        COMMAND_PLATFORMS
            .iter()
            .map(|(name, cells)| {
                let commands = sim_commands_of(Row::Command(name));
                let commands = commands.iter().map(|c| format!("sim {c}")).collect();
                (*name, commands, cells.iter().map(of_kind).collect())
            })
            .collect(),
        &tools,
    ));
    out.push_str(&section(
        "The runner's commands",
        "Rows are the commands that bring a runner up, keep it or take it away. Given\na port and no device, `runner down`, `runner cycle` and `runner supervise`\nact on the iOS runner recorded there.",
        "Row",
        &kinds,
        RUNNER_PLATFORMS
            .iter()
            .map(|(name, cells)| {
                let command = name.replacen('_', " ", 1);
                (*name, vec![command], cells.iter().map(of_kind).collect())
            })
            .collect(),
        &tools,
    ));
    out.push_str(&section(
        "Verbs by operating system",
        "Rows are methods of `Driver` in the Rust SDK that some system refuses or\ncarries out in its own way. These cells were read from the source of the\nrunners and drivers; they are not measured on a device. `unknown` means\nnobody has established it. A dash under Command means no command is that\nverb alone.",
        "Method",
        &DeviceOs::ALL.map(DeviceOs::name),
        VERB_PLATFORMS
            .iter()
            .map(|(name, cells)| {
                let commands = VERB_COMMANDS
                    .iter()
                    .filter(|(verb, _)| verb == name)
                    .filter_map(|(_, command)| command.map(str::to_string))
                    .collect();
                let cells = DeviceOs::ALL
                    .into_iter()
                    .zip(cells)
                    .map(|(os, cell)| of_verb(name, os, cell))
                    .collect();
                (*name, commands, cells)
            })
            .collect(),
        &tools,
    ));
    out
}

/// One cell: the word in the table, and why and what instead where refused.
struct Cell {
    word: String,
    refused: Option<(&'static str, &'static str)>,
}

fn of_kind(cell: &Availability) -> Cell {
    match cell {
        Availability::Works => Cell {
            word: "works".into(),
            refused: None,
        },
        Availability::RefusedByName { rule, why, instead } => Cell {
            word: format!("refused: `{}`", rule.name()),
            refused: Some((why, instead)),
        },
    }
}

fn of_verb(verb: &str, os: DeviceOs, cell: &VerbCell) -> Cell {
    let only = ONLY_WHERE.iter().find(|(v, o, _)| *v == verb && *o == os);
    match (cell, only) {
        (VerbCell::NotMeasured, _) => Cell {
            word: "unknown".into(),
            refused: None,
        },
        (VerbCell::Measured(Availability::Works), Some((_, _, only))) => Cell {
            word: format!("works on {only}"),
            refused: None,
        },
        (VerbCell::Measured(cell), _) => of_kind(cell),
    }
}

fn or_dash(names: Vec<String>) -> String {
    match names.as_slice() {
        [] => "—".to_string(),
        names => names.join(", "),
    }
}

type Line = (&'static str, Vec<String>, Vec<Cell>);

fn section(
    title: &str,
    said: &str,
    first: &str,
    columns: &[&str],
    rows: Vec<Line>,
    tools: &[(String, String)],
) -> String {
    let mut out = format!(
        "\n## {title}\n\n{said}\n\n| {first} | Command | MCP tool | {} |\n|{}\n",
        columns.join(" | "),
        "---|".repeat(columns.len() + 3)
    );
    let mut why = String::from("\n| Refused | On | Why | Instead |\n|---|---|---|---|\n");
    for (name, commands, cells) in rows {
        let tool: Vec<String> = tools
            .iter()
            .filter(|(of, _)| commands.contains(of))
            .map(|(_, tool)| format!("`{tool}`"))
            .collect();
        let words: Vec<&str> = cells.iter().map(|c| c.word.as_str()).collect();
        out.push_str(&format!(
            "| `{name}` | {} | {} | {} |\n",
            or_dash(commands.iter().map(|c| format!("`smix {c}`")).collect()),
            or_dash(tool),
            words.join(" | ")
        ));
        // devices refused in the same words share a line
        let mut said: Vec<((&str, &str), Vec<&str>)> = Vec::new();
        for (column, cell) in columns.iter().zip(&cells) {
            let Some(refused) = cell.refused else {
                continue;
            };
            match said.iter_mut().find(|(words, _)| *words == refused) {
                Some((_, on)) => on.push(column),
                None => said.push((refused, vec![column])),
            }
        }
        for ((because, instead), on) in said {
            why.push_str(&format!(
                "| `{name}` | {} | {} | {} |\n",
                on.join(", "),
                cell(because),
                cell(instead)
            ));
        }
    }
    out + &why
}
