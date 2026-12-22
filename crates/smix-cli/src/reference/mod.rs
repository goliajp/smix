//! The two pages of the guides that are written from the code: every
//! command with its arguments, and what each kind of device can do.
//!
//! The tests compare the pages with what the code says now. With
//! `SMIX_REFERENCE_TO=<dir>` they are written there instead.

mod commands;
mod matrix;
mod tests;

use clap::Command;

const WRITTEN_BY: &str = "scripts/dev/the-reference-is-what-the-code-says.sh --write";

/// The command line as `smix` parses it, with every command's usage line
/// and the arguments each command inherits filled in.
fn shipped() -> Command {
    let mut cli = crate::args::parsed::command();
    cli.build();
    cli
}

/// Every command that runs something, by its path without `smix`.
fn leaves(cli: &Command) -> Vec<(String, &Command)> {
    let mut found = Vec::new();
    let mut open = vec![(String::new(), cli)];
    while let Some((path, cmd)) = open.pop() {
        let below: Vec<&Command> = below(cmd).collect();
        for sub in &below {
            open.push((
                format!("{path} {}", sub.get_name()).trim().to_string(),
                *sub,
            ));
        }
        if below.is_empty() {
            found.push((path, cmd));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn below(cmd: &Command) -> impl Iterator<Item = &Command> {
    cmd.get_subcommands()
        .filter(|sub| sub.get_name() != "help" && !sub.is_hide_set())
}

/// `text` for a table cell: one line, its pipes and angle brackets kept
/// from being read as markup.
fn cell(text: &str) -> String {
    markup(text)
        .replace('|', "\\|")
        .replace("\n\n", "<br>")
        .replace('\n', " ")
}

/// `text` with a `<` that would open an HTML tag escaped, outside code
/// spans.
fn markup(text: &str) -> String {
    text.split('`')
        .enumerate()
        .map(|(at, part)| match at % 2 {
            0 => escaped(part),
            _ => part.to_string(),
        })
        .collect::<Vec<_>>()
        .join("`")
}

fn escaped(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let (before, tail) = rest.split_at(at);
        out.push_str(before);
        if tail[1..].starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
        {
            out.push('\\');
        }
        out.push('<');
        rest = &tail[1..];
    }
    out + rest
}
