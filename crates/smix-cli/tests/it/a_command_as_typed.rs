//! A `smix …` command as a page or a message gives it, held against the
//! help of the command it names.

use super::documented_flags_exist::help_for;
use super::one_name_per_meaning::{long_options, subcommands};

/// `smix runner up --runner-port 1 x` → the words before the first flag or
/// argument, the flags, and the arguments.
pub(super) struct Typed {
    pub(super) words: Vec<String>,
    pub(super) flags: Vec<Flag>,
    extras: Vec<String>,
}

pub(super) struct Flag {
    /// `device` for `--device`, `-o` for `-o`.
    pub(super) name: String,
    /// The word after it, which is an argument when the flag takes none.
    next: Option<String>,
    /// `--device=x`.
    with_value: bool,
}

/// The words of a command line as a shell splits it: a quoted stretch is
/// part of one word.
fn words(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    for c in line.chars() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            (None, c) if c.is_whitespace() => {
                if !word.is_empty() {
                    found.push(std::mem::take(&mut word));
                }
            }
            (_, c) => word.push(c),
        }
    }
    if !word.is_empty() {
        found.push(word);
    }
    found
}

/// The lines of `doc` inside its code blocks: a sentence of the text may
/// begin a line with `smix` too.
pub(super) fn in_code_blocks(doc: &str) -> String {
    let mut inside = false;
    let mut kept = String::new();
    for line in doc.lines() {
        if line.trim_start().starts_with("```") {
            inside = !inside;
        } else if inside {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    kept
}

/// The commands of `doc`: each line that begins with `smix`, with the lines
/// a `\\` carries it over.
pub(super) fn commands_in(doc: &str) -> Vec<Typed> {
    doc.replace("\\\n", " ")
        .lines()
        .filter_map(|line| {
            line.trim()
                .trim_start_matches("$ ")
                .strip_prefix("smix ")
                .and_then(typed)
        })
        .collect()
}

/// What follows `smix `, up to what belongs to another program or a comment.
fn typed(rest: &str) -> Option<Typed> {
    let ends = [" | ", " # ", " && ", " || ", " > "];
    let end = ends.iter().filter_map(|e| rest.find(e)).min();
    let mut typed = Typed {
        words: Vec::new(),
        flags: Vec::new(),
        extras: Vec::new(),
    };
    let mut after_a_flag = false;
    for word in words(&rest[..end.unwrap_or(rest.len())]) {
        // what follows is for the app
        if word == "--" {
            break;
        }
        // `[--json]` in a synopsis is the flag, given or not
        let word = word.trim_start_matches('[').trim_end_matches(']');
        let short = word.len() == 2 && word.starts_with('-');
        if short || word.starts_with("--") {
            let (name, value) = match word.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (word, None),
            };
            let name = name.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '-');
            after_a_flag = value.is_none();
            typed.flags.push(Flag {
                name: name.strip_prefix("--").unwrap_or(name).to_string(),
                next: None,
                with_value: value.is_some(),
            });
        } else if std::mem::take(&mut after_a_flag) {
            let flag = typed.flags.last_mut().expect("a flag before its value");
            flag.next = Some(word.to_string());
        } else if typed.flags.is_empty()
            && typed.extras.is_empty()
            && !word.is_empty()
            && word.chars().all(|c| c.is_ascii_lowercase() || c == '-')
        {
            typed.words.push(word.to_string());
        } else {
            typed.extras.push(word.to_string());
        }
    }
    (!typed.words.is_empty()).then_some(typed)
}

/// The command the words after `smix` name, and the words left over: a word
/// is a command only where the help above it lists it.
fn command_of(words: &[String]) -> (Vec<&str>, &[String]) {
    let mut path: Vec<&str> = Vec::new();
    for word in words {
        let help = help_for(&path).expect("a listed command has a help");
        if !subcommands(&help).iter().any(|name| name == word) {
            break;
        }
        path.push(word);
    }
    let left = &words[path.len()..];
    (path, left)
}

/// What a command's usage line says it takes.
struct Usage {
    /// How many positional arguments at most; `None` when the last repeats.
    most: Option<usize>,
    /// How many of them it does not run without.
    fewest: usize,
    /// The options it does not run without, each as the names one of which
    /// has to be given.
    required: Vec<Vec<String>>,
}

/// clap prints `Usage: smix sim create [OPTIONS] --name <NAME> <--ios|--android>`:
/// what stands in `[…]` can be left out, and what follows `--` is for the app.
fn usage(help: &str) -> Usage {
    let line = help
        .lines()
        .find(|l| l.trim_start().starts_with("Usage:"))
        .expect("a help has a usage line");
    let line = line.split(" [-- ").next().unwrap_or(line);
    let mut takes = Usage {
        most: Some(0),
        fewest: 0,
        required: Vec::new(),
    };
    let mut after_a_flag = false;
    for word in line.split_whitespace() {
        let value = std::mem::replace(&mut after_a_flag, word.starts_with("--"));
        if let Some(flag) = word.strip_prefix("--") {
            takes.required.push(vec![flag.to_string()]);
        } else if word.starts_with("<--") {
            let names = word.trim_matches(['<', '>']).split('|');
            let names = names.map(|name| name.trim_start_matches('-').to_string());
            takes.required.push(names.collect());
        } else if !value
            && word.starts_with(['<', '['])
            && !matches!(word, "[OPTIONS]" | "[COMMAND]" | "<COMMAND>")
        {
            takes.fewest += usize::from(word.starts_with('<'));
            takes.most = takes.most.filter(|_| !word.ends_with("...")).map(|n| n + 1);
        }
    }
    takes
}

/// What a flag wants after it.
#[derive(Clone, Copy, PartialEq)]
enum Value {
    None,
    /// `[<SCOPE>]`
    May,
    Must,
}

/// The long name of a flag as it is typed, and whether it takes a value.
fn option<'a>(options: &'a [(String, String)], name: &str) -> Option<(&'a str, Value)> {
    let short = format!("{name}, ");
    options.iter().find_map(|(long, body)| {
        let shown = body.trim_start();
        let same = match name.starts_with('-') {
            true => shown.starts_with(&short),
            false => long == name,
        };
        let (_, after) = shown.split_once(&format!("--{long}"))?;
        let value = match after.strip_prefix([' ', '=']) {
            Some(shown) if shown.starts_with('<') => Value::Must,
            Some(shown) if shown.starts_with('[') => Value::May,
            _ => Value::None,
        };
        same.then_some((long.as_str(), value))
    })
}

/// What is wrong with a command as it is written, or how many flags of it
/// were looked up.
pub(super) fn judged(typed: &Typed) -> Result<usize, Vec<String>> {
    let (command, words) = command_of(&typed.words);
    if command.is_empty() {
        return Err(vec![format!(
            "`smix {}` is no command",
            typed.words.join(" ")
        )]);
    }
    let name = command.join(" ");
    let help = help_for(&command).expect("a listed command has a help");
    if !subcommands(&help).is_empty() {
        return Err(vec![format!(
            "`smix {name}` runs nothing without one of its commands, and is given {words:?}"
        )]);
    }
    let mut bogus = Vec::new();
    let options = long_options(&help);
    let mut flags = Vec::new();
    let mut given: Vec<&str> = words
        .iter()
        .chain(&typed.extras)
        .map(String::as_str)
        .collect();
    for flag in &typed.flags {
        let dashes = if flag.name.starts_with('-') { "" } else { "--" };
        match option(&options, &flag.name) {
            None => bogus.push(format!("`smix {name} {dashes}{}`", flag.name)),
            Some((long, takes)) => {
                flags.push(long);
                if takes == Value::Must && flag.next.is_none() && !flag.with_value {
                    bogus.push(format!("`smix {name} --{long}` is given no value"));
                }
                given.extend(flag.next.as_deref().filter(|_| takes == Value::None));
            }
        }
    }
    let takes = usage(&help);
    // a command named on its own is a mention, not one to type
    if given.len() + typed.flags.len() > 0 {
        for names in &takes.required {
            if !names.iter().any(|name| flags.contains(&name.as_str())) {
                let names = names.join(" or --");
                bogus.push(format!("`smix {name}` does not run without --{names}"));
            }
        }
        if given.len() < takes.fewest {
            bogus.push(format!(
                "`smix {name}` is given {given:?}, fewer positional arguments than it needs"
            ));
        }
    }
    if takes.most.is_some_and(|most| given.len() > most) {
        bogus.push(format!(
            "`smix {name}` is given {given:?}, more positional arguments than it takes"
        ));
    }
    if bogus.is_empty() {
        Ok(typed.flags.len())
    } else {
        Err(bogus)
    }
}
