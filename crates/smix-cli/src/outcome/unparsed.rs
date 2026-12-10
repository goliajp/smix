//! A command line refused before any command ran: clap's own refusals,
//! a 26 spelling, a selector named twice, an owner that is not a name.
//! `--json` is then read off the words as typed, and the failure is the
//! caller's own writing.

use super::failure::{Failure, Printed};
use smix_error::{Cause, FailureCode};
use std::sync::atomic::Ordering;

/// Whether `--json` was typed as a word of its own before any `--`.
///
/// A line that does not parse has no flags to ask; a `--json` meant as
/// the value of another flag is taken for the flag.
fn asked_in(argv: &[String]) -> bool {
    words(argv).any(|a| a == "--json")
}

fn words(argv: &[String]) -> impl Iterator<Item = &String> {
    argv.iter().skip(1).take_while(|a| *a != "--")
}

/// The deepest command the words name, as `sim boot`; a group when the
/// line stops or goes wrong at one.
fn verb_in(cli: &clap::Command, argv: &[String]) -> String {
    let mut at = cli;
    let mut path = Vec::new();
    for word in words(argv) {
        if let Some(below) = at.find_subcommand(word) {
            path.push(below.get_name());
            at = below;
        }
    }
    path.join(" ")
}

/// Whether the words stop at a command of its own, not at a group or at
/// nothing: only a command takes `--json`.
fn names_a_command(cli: &clap::Command, argv: &[String]) -> bool {
    let mut at = cli;
    for word in words(argv) {
        if let Some(below) = at.find_subcommand(word) {
            at = below;
        }
    }
    !at.has_subcommands()
}

/// [`refused`] for a line clap refused: where the words name no command,
/// `--json` is itself the word clap refuses, and nothing is printed.
pub(crate) fn refused_by_clap(argv: &[String], message: &str) {
    if names_a_command(&<crate::Cli as clap::CommandFactory>::command(), argv) {
        refused(argv, message);
    }
}

/// Print the failure of a line refused with `message`, when the line
/// asked for an object and names no command that cannot give one.
pub(crate) fn refused(argv: &[String], message: &str) {
    if !asked_in(argv) {
        return;
    }
    let verb = match super::running() {
        Some(parsed) => parsed.to_string(),
        None => verb_in(&<crate::Cli as clap::CommandFactory>::command(), argv),
    };
    if super::NO_JSON.contains(&verb.as_str()) {
        return;
    }
    // the words after `error: `, as every other failure's message is
    let message = message.trim();
    let message = message.strip_prefix("error: ").unwrap_or(message);
    let failure = Failure::said(Cause::Flow, FailureCode::DriverError, message.to_string());
    super::ANSWERED.store(true, Ordering::Relaxed);
    super::put(
        &Printed {
            verb: &verb,
            device: None,
            failure: &failure,
        },
        true,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn argv(line: &str) -> Vec<String> {
        std::iter::once("smix")
            .chain(line.split(' '))
            .map(String::from)
            .collect()
    }

    #[test]
    fn json_is_a_word_of_its_own_before_the_separator() {
        assert!(asked_in(&argv("sim boot --json --no-such")));
        assert!(!asked_in(&argv("sim boot --no-such")));
        assert!(!asked_in(&argv("sim exec --device d -- tool --json")));
        assert!(!asked_in(&argv("sim boot --jsonl")));
    }

    #[test]
    fn the_verb_is_the_deepest_command_the_words_name() {
        let cli = crate::Cli::command();
        assert_eq!(
            verb_in(&cli, &argv("sim boot --no-such --json")),
            "sim boot"
        );
        assert_eq!(
            verb_in(&cli, &argv("--owner me sim terminate")),
            "sim terminate"
        );
        assert_eq!(verb_in(&cli, &argv("sim no-such-command")), "sim");
        assert_eq!(verb_in(&cli, &argv("--no-such")), "");
    }

    #[test]
    fn a_group_and_a_bare_line_name_no_command() {
        let cli = crate::Cli::command();
        assert!(names_a_command(&cli, &argv("sim boot --version --json")));
        assert!(names_a_command(&cli, &argv("status --json --no-such")));
        assert!(!names_a_command(&cli, &argv("sim --json")));
        assert!(!names_a_command(&cli, &argv("--json")));
    }
}
