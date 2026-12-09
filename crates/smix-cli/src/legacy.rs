//! A command line written for smix 26 is answered with one sentence that
//! names the old spelling and the new one.
//!
//! 27 keeps one spelling for each meaning and accepts no other. Read from
//! the command line and the environment only: a refusal opens no ledger
//! and reaches no device.

mod table;

use clap::error::{ContextKind, ContextValue, ErrorKind};
pub(crate) use table::{GONE_COMMANDS, Kind, ROWS, Row};

/// Options every command takes, each with a value.
const GLOBAL_OPTIONS: &[&str] = &["--owner", "--host"];

/// The words after `smix` up to a `--`, without the global options.
fn words(argv: &[String]) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = argv.iter().skip(1).map(String::as_str);
    while let Some(word) = rest.next() {
        if word == "--" {
            break;
        }
        if GLOBAL_OPTIONS.contains(&word) {
            rest.next();
        } else if !GLOBAL_OPTIONS.iter().any(|g| has(&[word], g)) {
            out.push(word);
        }
    }
    out
}

/// Whether `flag` is among `words`, as `--flag` or `--flag=value`.
fn has(words: &[&str], flag: &str) -> bool {
    words.iter().any(|w| {
        w.strip_prefix(flag)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('='))
    })
}

/// The argument clap's refusal is about, without a value written after `=`.
fn refused_argument(e: &clap::Error) -> Option<&str> {
    match e.get(ContextKind::InvalidArg) {
        Some(ContextValue::String(s)) => Some(s.split('=').next().unwrap_or(s)),
        _ => None,
    }
}

/// Whether clap stopped at a word that 26 read as a positional and 27 has
/// no place for: a word it did not expect, a value another positional
/// could not take, `now` missing while a bare word is on the line, or a
/// bare word after a command that is gone.
fn stray_positional(e: &clap::Error, rest: &[&str], now: &str) -> bool {
    // a word after an option is taken for that option's value
    let bare = || {
        rest.iter().enumerate().any(|(i, w)| {
            !w.starts_with('-')
                && (i == 0 || !rest[i - 1].starts_with("--") || rest[i - 1].contains('='))
        })
    };
    match e.kind() {
        ErrorKind::InvalidSubcommand => bare(),
        ErrorKind::UnknownArgument | ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            refused_argument(e).is_some_and(|a| !a.starts_with('-'))
        }
        ErrorKind::MissingRequiredArgument => {
            let names_it = match e.get(ContextKind::InvalidArg) {
                Some(ContextValue::Strings(missing)) => missing
                    .iter()
                    .any(|m| has(&[m.split(' ').next().unwrap_or(m)], now)),
                _ => false,
            };
            names_it && bare()
        }
        _ => false,
    }
}

/// The option a variable fills: `SMIX_DEVICE` fills `--device`.
fn option_of(variable: &str) -> String {
    let name = variable.strip_prefix("SMIX_").unwrap_or(variable);
    format!("--{}", name.to_ascii_lowercase().replace('_', "-"))
}

fn answers(
    row: &Row,
    words: &[&str],
    env: &dyn Fn(&str) -> Option<String>,
    clap: Option<&clap::Error>,
) -> bool {
    let path: Vec<&str> = row.path.split(' ').collect();
    if !words.starts_with(&path) {
        return false;
    }
    let rest = &words[path.len()..];
    match (row.kind, clap) {
        (Kind::Env { now }, _) => {
            env(row.old).is_some_and(|v| !v.is_empty())
                && env(now).is_none()
                && !has(rest, &option_of(now))
        }
        (Kind::Option, Some(e)) => match e.kind() {
            // a positional that takes a leading hyphen reads the old option
            // as its value, and clap stops at the word after it
            ErrorKind::UnknownArgument => refused_argument(e)
                .is_some_and(|a| a == row.old || (!a.starts_with('-') && has(rest, row.old))),
            ErrorKind::InvalidSubcommand => has(rest, row.old),
            _ => false,
        },
        (Kind::Command, Some(e)) => e.kind() == ErrorKind::InvalidSubcommand,
        (Kind::Positional { now }, Some(e)) => !has(rest, now) && stray_positional(e, rest, now),
        (Kind::Option | Kind::Command | Kind::Positional { .. }, None) => false,
    }
}

/// The sentence for the 26 spelling on this command line, if it has one.
///
/// `clap` is the refusal clap gave, or `None` when it accepted the line:
/// an old variable is refused either way, the rest only when clap could
/// not read the line.
pub(crate) fn refusal(
    argv: &[String],
    env: &dyn Fn(&str) -> Option<String>,
    clap: Option<&clap::Error>,
) -> Option<&'static str> {
    let words = words(argv);
    ROWS.iter()
        .chain(GONE_COMMANDS)
        .find(|row| answers(row, &words, env, clap))
        .map(|row| row.sentence)
}

/// The sentence of the row for `old` on `smix <path>`.
pub(crate) fn sentence(path: &str, old: &str) -> &'static str {
    ROWS.iter()
        .find(|row| row.path == path && row.old == old)
        .map(|row| row.sentence)
        .expect("the table has a row for every 26 spelling a command names")
}

/// The sentence for a 26 line clap read as something else: only `sim
/// settings` takes a list of words where the device used to stand.
pub(crate) fn read_another_way(cmd: &crate::Cmd) -> Option<&'static str> {
    if let crate::Cmd::Sim {
        action: crate::SimAction::Settings(args),
    } = cmd
        && crate::settings_cmd::device_given_as_a_setting(args)
    {
        return Some(sentence("sim settings", "DEVICE"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn said(line: &str, env: &[(&str, &str)]) -> Option<&'static str> {
        let argv: Vec<String> = std::iter::once("smix")
            .chain(line.split(' '))
            .map(str::to_string)
            .collect();
        let env = |name: &str| {
            env.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.to_string())
        };
        match crate::Cli::try_parse_from(&argv) {
            Ok(cli) => refusal(&argv, &env, None).or_else(|| read_another_way(&cli.cmd)),
            Err(e) => refusal(&argv, &env, Some(&e)),
        }
    }

    #[test]
    fn every_row_answers_its_own_sample() {
        let mut wrong = Vec::new();
        for row in ROWS.iter().chain(GONE_COMMANDS) {
            let env: Vec<(&str, &str)> = match row.kind {
                Kind::Env { .. } => vec![(row.old, "legacy-device")],
                Kind::Option | Kind::Positional { .. } | Kind::Command => Vec::new(),
            };
            if said(row.sample, &env) != Some(row.sentence) {
                let argv = std::iter::once("smix").chain(row.sample.split(' '));
                wrong.push(format!(
                    "`smix {}` → {:?}, clap: {:?}",
                    row.sample,
                    said(row.sample, &env),
                    crate::Cli::try_parse_from(argv).err()
                ));
            }
        }
        assert_eq!(ROWS.len() + GONE_COMMANDS.len(), 131);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_global_option_before_the_command_does_not_hide_it() {
        assert_eq!(
            said("--owner t1 sim boot legacy-device", &[]),
            Some(sentence("sim boot", "DEVICE"))
        );
        assert_eq!(
            said("--host=mini2 tap --port 1 id:x", &[]),
            Some(sentence("tap", "--port"))
        );
    }

    #[test]
    fn words_after_a_double_dash_are_the_app_s_own() {
        // the app's own `--device` does not make the line a 27 one
        assert_eq!(
            said("sim launch legacy-device a.b -- --device x", &[]),
            Some(sentence("sim launch", "DEVICE"))
        );
    }

    #[test]
    fn a_27_line_with_its_own_mistake_is_left_to_clap() {
        for line in [
            "sim boot",
            "sim boot --wait-ms 5",
            "sim boot --device d --no-such-flag",
            "sim terminate --device d --app a.b extra",
            "swipe --no-such-flag",
            "no-such-command --port 1",
        ] {
            assert_eq!(said(line, &[]), None, "{line}");
        }
    }
}
