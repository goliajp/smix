//! What `--help` says of the whole command line, worked out from the tables
//! rather than typed: which family each command is in, which kinds of
//! device a `smix sim` command works on, and how many flow verbs there are.

use crate::outcome::device_kind_word;
use crate::sim_guard::sim_row_named;
use clap::Command;
use smix_sdk::device_control::Availability;
use smix_simctl::registry::DeviceKind;

/// A group of commands, as the root help lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    Machine,
    Device,
    Runner,
    Flow,
    Screen,
    Act,
    Author,
    Record,
    Check,
}

impl Family {
    /// Every family, in the order the help lists them.
    pub(crate) const ALL: [Self; 9] = [
        Self::Machine,
        Self::Device,
        Self::Runner,
        Self::Flow,
        Self::Screen,
        Self::Act,
        Self::Author,
        Self::Record,
        Self::Check,
    ];

    pub(crate) fn heading(self) -> &'static str {
        match self {
            Family::Machine => "This machine",
            Family::Device => "Devices and who holds them",
            Family::Runner => "The runner and its capsule",
            Family::Flow => "Flows",
            Family::Screen => "Read the screen and answer its system popups (needs a runner)",
            Family::Act => "Look for elements and act on them (needs a runner)",
            Family::Author => "Write flows",
            Family::Record => "Record",
            Family::Check => "Look into smix itself",
        }
    }
}

/// The family of each command of `smix`, by its name.
pub(crate) const FAMILIES: &[(&str, Family)] = &[
    ("status", Family::Machine),
    ("cleanup", Family::Machine),
    ("doctor", Family::Machine),
    ("down", Family::Machine),
    ("sim", Family::Device),
    ("lease", Family::Device),
    ("guard", Family::Device),
    ("runner", Family::Runner),
    ("capsule", Family::Runner),
    ("run", Family::Flow),
    ("tree", Family::Screen),
    ("describe", Family::Screen),
    ("system-popups", Family::Screen),
    ("system-popup-action", Family::Screen),
    ("find", Family::Act),
    ("wait-for", Family::Act),
    ("tap", Family::Act),
    ("long-press", Family::Act),
    ("fill", Family::Act),
    ("clear", Family::Act),
    ("press-key", Family::Act),
    ("hide-keyboard", Family::Act),
    ("swipe", Family::Act),
    ("scroll", Family::Act),
    ("drag", Family::Act),
    ("pinch", Family::Act),
    ("hover", Family::Act),
    ("rotate-crown", Family::Act),
    ("window-size", Family::Act),
    ("migrate", Family::Author),
    ("annotate", Family::Author),
    ("authoring", Family::Author),
    ("record", Family::Record),
    ("bench", Family::Check),
    ("diagnostic", Family::Check),
];

/// `cli` with its help completed from the tables.
pub(crate) fn with_the_tables_said(cli: Command) -> Command {
    cli.after_long_help(families())
        .mut_subcommand("run", |run| {
            also_says(
                run,
                format!(
                    "A step is one of {} flow verbs; docs/ai-guide/02-yaml-reference.md lists them.",
                    smix_verbs::VERB_TABLE.len()
                ),
            )
        })
        .mut_subcommand("sim", |sim| said_where_it_works(sim, ""))
}

/// The commands by family. A test holds them against the command tree.
fn families() -> String {
    let mut out = String::from("Commands by family:");
    for family in Family::ALL {
        let names: Vec<&str> = FAMILIES
            .iter()
            .filter(|(_, of)| *of == family)
            .map(|(name, _)| *name)
            .collect();
        out.push_str(&format!(
            "\n  {}:\n    {}",
            family.heading(),
            names.join(", ")
        ));
    }
    out
}

/// Each command of `smix sim` that acts on a device says which kinds it
/// works on.
fn said_where_it_works(cmd: Command, path: &str) -> Command {
    if cmd.has_subcommands() {
        let names: Vec<String> = cmd
            .get_subcommands()
            .map(|sub| sub.get_name().to_string())
            .collect();
        return names.into_iter().fold(cmd, |cmd, name| {
            let below = format!("{path} {name}");
            cmd.mut_subcommand(name, |sub| said_where_it_works(sub, below.trim_start()))
        });
    }
    match works_on(path) {
        Some(said) => also_says(cmd, said),
        None => cmd,
    }
}

/// The kinds of device `smix sim <path>` works on; `None` for a command
/// that acts on no device.
fn works_on(path: &str) -> Option<String> {
    let row = sim_row_named(path)?;
    let (mut works, mut refused) = (Vec::new(), 0);
    for kind in DeviceKind::ALL {
        match row.cell(kind)? {
            Availability::Works => works.push(device_kind_word(kind)),
            Availability::RefusedByName { .. } => refused += 1,
        }
    }
    let rest = match refused {
        0 => "",
        _ => "\nAny other kind is refused, with why and what to do instead.",
    };
    Some(format!("Works on: {}{rest}", works.join(", ")))
}

fn also_says(cmd: Command, said: String) -> Command {
    let said = match cmd.get_after_help() {
        Some(already) => format!("{already}\n\n{said}"),
        None => said,
    };
    cmd.after_help(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim_guard::every_verb::tests::{every_sim_action, typed};
    use crate::sim_guard::{Row, row_of};
    use clap::CommandFactory;

    fn help_of(path: &str) -> String {
        let mut at = with_the_tables_said(crate::Cli::command());
        for name in path.split(' ') {
            at = at
                .find_subcommand(name)
                .unwrap_or_else(|| panic!("no `{path}`"))
                .clone();
        }
        at.render_long_help().to_string()
    }

    /// The kinds a `sim` command's help says it works on are the working
    /// cells of the row its parsed action leads to.
    #[test]
    fn a_sim_command_s_help_says_where_it_works() {
        let (mut on_a_device, mut on_none) = (0, 0);
        for (verb, action) in every_sim_action() {
            let verb = typed(verb, &action);
            let help = help_of(&format!("sim {verb}"));
            let said: Vec<&str> = help
                .lines()
                .filter_map(|l| l.trim().strip_prefix("Works on: "))
                .collect();
            let row = row_of(&action);
            if row == Row::NoDevice {
                assert!(
                    said.is_empty(),
                    "`smix sim {verb}` acts on no device: {said:?}"
                );
                on_none += 1;
                continue;
            }
            let works: Vec<&str> = DeviceKind::ALL
                .into_iter()
                .filter(|kind| row.cell(*kind) == Some(Availability::Works))
                .map(device_kind_word)
                .collect();
            assert_eq!(said, [works.join(", ")], "`smix sim {verb} --help`");
            assert_eq!(
                help.contains("Any other kind is refused"),
                works.len() < DeviceKind::ALL.len(),
                "{help}"
            );
            on_a_device += 1;
        }
        assert_eq!((on_a_device, on_none), (33, 8));
    }
}
