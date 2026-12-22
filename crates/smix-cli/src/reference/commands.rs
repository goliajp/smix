//! `cli-reference.md`: a section for each command, from the command tree.

use super::{WRITTEN_BY, cell, leaves, markup};
use crate::args::{FAMILIES, Family};
use clap::{Arg, Command};

const CLI_PAGE: &str = "05-cli.md";
const MATRIX_PAGE: &str = "capability-matrix.md";

pub(super) fn page(cli: &Command) -> String {
    let leaves = leaves(cli);
    let mut out = format!(
        "# Command reference\n\n\
         <!-- written by `{WRITTEN_BY}`; an edit by hand is undone -->\n\n\
         > Every command of `smix` and every argument it takes, as `--help` has\n\
         > them. What the commands print, how they fail and worked examples are\n\
         > in [05 — CLI]({CLI_PAGE}); which device each works on is in the\n\
         > [capability matrix]({MATRIX_PAGE}).\n\n\
         There are {} commands. A command that takes `--json` prints one object\n\
         with it; the others say why they do not on a line that starts `No --json:`.\n\n\
         ## On every command\n\n{}",
        leaves.len(),
        table(cli.get_arguments().filter(|a| a.is_global_set())),
    );
    for family in Family::ALL {
        out.push_str(&format!("\n## {}\n", family.heading()));
        for (name, of) in FAMILIES {
            if *of != family {
                continue;
            }
            for (path, cmd) in &leaves {
                if path.split(' ').next() == Some(name) {
                    out.push_str(&section(path, cmd));
                }
            }
        }
    }
    out
}

/// The arguments a command has of its own: not the ones every command
/// takes, and not `--help`.
pub(super) fn own_arguments(cmd: &Command) -> impl Iterator<Item = &Arg> {
    cmd.get_arguments()
        .filter(|a| !a.is_global_set() && !a.is_hide_set() && a.get_id() != "help")
}

/// How an argument is written on a command line.
pub(super) fn spelled(arg: &Arg) -> String {
    let value = || {
        arg.get_value_names()
            .map(|names| {
                names
                    .iter()
                    .map(|n| format!("<{n}>"))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default()
    };
    let short = arg
        .get_short()
        .map(|c| format!("-{c}, "))
        .unwrap_or_default();
    match (arg.get_long(), arg.get_action().takes_values()) {
        (Some(long), true) => format!("{short}--{long} {}", value()),
        (Some(long), false) => format!("{short}--{long}"),
        (None, _) => value(),
    }
}

fn section(path: &str, cmd: &Command) -> String {
    let usage = cmd.clone().render_usage().to_string();
    let usage = usage.trim_start_matches("Usage: ");
    let mut out = format!("\n### `smix {path}`\n");
    if let Some(said) = cmd.get_long_about().or(cmd.get_about()) {
        out.push_str(&prose(&said.to_string()));
    }
    out.push_str(&format!("\n```text\n{usage}\n```\n"));
    if own_arguments(cmd).next().is_some() {
        out.push('\n');
        out.push_str(&table(own_arguments(cmd)));
    }
    if let Some(after) = cmd.get_after_help() {
        out.push_str(&prose(&after.to_string()));
    }
    out
}

/// A help text as a paragraph, or as it stands where it is laid out in
/// columns.
fn prose(text: &str) -> String {
    let text = text.trim();
    match text {
        "" => String::new(),
        laid_out if laid_out.lines().any(|l| l.starts_with("  ")) => {
            format!("\n```text\n{laid_out}\n```\n")
        }
        paragraph => format!("\n{}\n", markup(paragraph)),
    }
}

fn table<'a>(args: impl Iterator<Item = &'a Arg>) -> String {
    let mut out =
        String::from("| Argument | Default | Environment | What it does |\n|---|---|---|---|\n");
    for arg in args {
        out.push_str(&row(arg));
    }
    out
}

fn row(arg: &Arg) -> String {
    let mut name = format!("`{}`", spelled(arg).replace('|', "\\|"));
    if arg.is_required_set() {
        name.push_str(" (required)");
    }
    let default: Vec<String> = match arg.get_action().takes_values() {
        true => arg
            .get_default_values()
            .iter()
            .map(|v| format!("`{}`", v.to_string_lossy()))
            .collect(),
        // a switch left out is off
        false => Vec::new(),
    };
    let env = arg
        .get_env()
        .map(|name| format!("`{}`", name.to_string_lossy()));
    let mut said = arg
        .get_long_help()
        .or(arg.get_help())
        .map(ToString::to_string)
        .unwrap_or_default();
    let words: Vec<String> = match arg.get_action().takes_values() {
        true => arg
            .get_possible_values()
            .iter()
            .filter(|v| !v.is_hide_set())
            .map(|v| format!("`{}`", v.get_name()))
            .collect(),
        false => Vec::new(),
    };
    if !words.is_empty() {
        said.push_str(&format!("\n\nOne of {}", words.join(", ")));
    }
    let or_dash = |s: String| if s.is_empty() { "—".to_string() } else { s };
    format!(
        "| {name} | {} | {} | {} |\n",
        or_dash(cell(&default.join(", "))),
        env.unwrap_or_else(|| "—".to_string()),
        cell(&said)
    )
}
