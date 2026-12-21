//! No test command loses the runner port `smix()` sets.
//!
//! A command given no port of its own asks 22087 or 28080 of this machine,
//! where another's runner may answer and turn or tap its device. A command
//! loses the port `smix()` set when it removes the variable, clears the
//! whole environment, or starts the binary itself, and each of those has
//! to set a port again in the same chain or be listed in `KEPT`. A listed
//! function is pinned by how many times it drops the port and by how many
//! times the rest of the tests name it, so a new removal inside it, or a
//! new caller of a shared helper that drops the port, is not let through
//! by the entry of the old ones.

use std::path::Path;

use super::source_tree::{code_only, files};

const VARIABLE: &str = "SMIX_RUNNER_PORT";

/// The file that starts the binary for every other test, and sets the
/// port there.
const THE_BINARY: &str = "smix-cli/tests/it/the_smix_binary.rs";

/// This file, which writes the patterns it looks for.
const THIS: &str = "smix-cli/tests/it/the_smix_binary_keeps_its_port.rs";

/// The test trees walked, under `crates/`.
const TREES: [&str; 2] = ["smix-cli/tests", "smix-adapter-maestro/tests"];

/// A way a command loses the port `smix()` set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drop {
    Removed,
    Cleared,
    Started,
}

impl Drop {
    const ALL: [Self; 3] = [Self::Removed, Self::Cleared, Self::Started];

    /// The call as a test writes it.
    fn written(self) -> String {
        match self {
            Self::Removed => format!("env_remove(\"{VARIABLE}\")"),
            Self::Cleared => format!("env_{}()", "clear"),
            Self::Started => format!("env!(\"CARGO_BIN_EXE_{}\")", "smix"),
        }
    }

    /// The same calls in `code`, counted by a matcher of another shape:
    /// the call's distinctive word, and what stands right before or
    /// after it read over any white space.
    fn counted(self, code: &str) -> usize {
        let (word, before, after) = match self {
            Self::Removed => (format!("\"{VARIABLE}\""), "env_remove(", ")"),
            Self::Cleared => ("env_clear".to_string(), "", "()"),
            Self::Started => ("\"CARGO_BIN_EXE_smix\"".to_string(), "env!(", ")"),
        };
        code.match_indices(&word)
            .filter(|(at, _)| {
                code[..*at].trim_end().ends_with(before)
                    && code[at + word.len()..].trim_start().starts_with(after)
            })
            .count()
    }
}

/// A function whose commands lose the port and set none again, with how
/// many times it does so, how many times the other tests name it, and why
/// each of its commands still reaches no runner of this machine.
struct Kept {
    file: &'static str,
    function: &'static str,
    drops: usize,
    named: usize,
    why: &'static str,
}

const KEPT: &[Kept] = &[
    Kept {
        file: "smix-cli/tests/it/a_runner_failure_says_whose_it_is_down_and_dial.rs",
        function: "down_naming_no_runner",
        drops: 1,
        named: 1,
        why: "the row is `runner down` with neither a device nor a port of any kind, which is \
              refused before a runner is dialled (runner_down.rs unnamed_down_port, \
              PortSaid::Neither)",
    },
    Kept {
        file: "smix-cli/tests/it/a_runner_failure_says_whose_it_is_down_and_dial.rs",
        function: "tree_with_a_ledger_that_does_not_read",
        drops: 1,
        named: 1,
        why: "the row is a ledger that does not read, which the port ladder reads only when \
              no port is typed or exported (smix-target port.rs `port`); the read fails \
              before a runner is dialled (TargetError::PortUnreadable)",
    },
    Kept {
        file: "smix-cli/tests/it/a_runner_or_a_capsule_changed_is_read_back.rs",
        function: "a_capsule_taken_down_is_read_back_from_its_record_and_its_port",
        drops: 1,
        named: 0,
        why: "`capsule down` works on the port its record names (cmd/capsule.rs, `recorded`); \
              the test reads the result of a down with no port exported, which has no \
              `environmentRunnerPort`",
    },
    Kept {
        file: "smix-cli/tests/it/a_runner_or_a_capsule_changed_is_read_back.rs",
        function: "said_beside",
        drops: 1,
        named: 1,
        why: "`capsule down` works on the port the old record names (cmd/capsule.rs, \
              `recorded`); the result read is that of a down with no port exported",
    },
    Kept {
        file: "smix-cli/tests/it/a_runner_or_a_capsule_changed_is_read_back.rs",
        function: "down_given",
        drops: 1,
        named: 4,
        why: "every caller types a port or exports one itself, the one it is about, and \
              `capsule down` works on the recorded port",
    },
    Kept {
        file: "smix-cli/tests/it/runner_down_asks_who_holds_it.rs",
        function: "down_with_neither_a_device_nor_a_port_stops_nothing",
        drops: 1,
        named: 0,
        why: "the test is that `runner down` with no port of any kind is refused before a \
              runner is dialled (runner_down.rs unnamed_down_port, PortSaid::Neither)",
    },
    Kept {
        file: "smix-cli/tests/it/a_failed_android_runner_up_names_what_it_left.rs",
        function: "a_bring_up_refused_after_it_answered",
        drops: 1,
        named: 4,
        why: "the environment is cleared and `runner up` is typed the stand-in's \
              --runner-port, the first rung of the port ladder (smix-target port.rs, \
              PortFrom::Flag)",
    },
    Kept {
        file: "smix-cli/tests/it/runner_up_on_android_builds_and_brings_it_up.rs",
        function: "runner_up_on_android_builds_the_apk_and_brings_the_runner_up",
        drops: 1,
        named: 0,
        why: "the environment is cleared and `runner up` is typed the stand-in's \
              --runner-port, the first rung of the port ladder (smix-target port.rs, \
              PortFrom::Flag)",
    },
    Kept {
        file: "smix-cli/tests/it/a_node_asks_its_own_registry.rs",
        function: "reach_the_node",
        drops: 1,
        named: 1,
        why: "the binary is linked into the node's checkout, where the stand-in ssh runs it \
              in the environment of the `smix()` command that started the run, and the \
              roster names a port nobody listens on",
    },
];

/// The function the line at `at` of `lines` belongs to: the nearest line
/// at or before it that declares one.
fn enclosing_fn(lines: &[&str], at: usize) -> String {
    lines[..=at]
        .iter()
        .rev()
        .find_map(|line| declared(line))
        .expect("a site inside a function")
}

/// The name `line` declares a function by, if it does.
fn declared(line: &str) -> Option<String> {
    let mut rest = line.trim_start();
    if let Some(after) = rest.strip_prefix("pub") {
        rest = match after.strip_prefix('(') {
            Some(scoped) => scoped.split_once(')')?.1,
            None => after,
        }
        .trim_start();
    }
    for qualifier in ["const ", "async ", "unsafe "] {
        rest = rest.strip_prefix(qualifier).unwrap_or(rest).trim_start();
    }
    let name: String = rest
        .strip_prefix("fn ")?
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// What a site of a drop is followed by in its chain.
#[derive(Debug)]
struct Site {
    line: usize,
    drop: Drop,
    function: String,
    set_again: bool,
}

/// Each drop of the port in `text`, line by line, comment lines aside.
fn sites(text: &str, drops: &[Drop]) -> Vec<Site> {
    let set_again = format!(".env(\"{VARIABLE}\"");
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        for &drop in drops {
            let written = drop.written();
            let Some(column) = line.find(&written) else {
                continue;
            };
            let rest = lines[at + 1..].join("\n");
            let chain = format!("{}\n{rest}", &line[column + written.len()..]);
            let chain = chain.split_once(';').map_or(chain.as_str(), |(c, _)| c);
            found.push(Site {
                line: at + 1,
                drop,
                function: enclosing_fn(&lines, at),
                set_again: chain.contains(&set_again),
            });
        }
    }
    found
}

/// The lines of `text` that set the variable to a machine's own default
/// port, written out.
fn defaults_set(text: &str) -> Vec<usize> {
    let named = format!("\"{VARIABLE}\",");
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            line.split_once(&named).is_some_and(|(_, value)| {
                let value = value.split(')').next().unwrap_or(value);
                value.contains("22087") || value.contains("28080")
            })
        })
        .map(|(at, _)| at + 1)
        .collect()
}

/// How many times the code of `files` names `function` outside a line
/// that declares it.
fn named(files: &[(String, String)], function: &str) -> usize {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    files
        .iter()
        .flat_map(|(_, text)| {
            code_only(text)
                .lines()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|line| declared(line).as_deref() != Some(function))
        .map(|line| {
            line.match_indices(function)
                .filter(|(at, _)| {
                    !line[..*at].ends_with(word) && !line[at + function.len()..].starts_with(word)
                })
                .count()
        })
        .sum()
}

/// Every `.rs` file of the trees walked but this one, keyed by its path
/// under `crates/`.
fn walked() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crates directory");
    TREES
        .iter()
        .flat_map(|tree| files(&crates.join(tree), "rs"))
        .map(|(path, text)| {
            let file = path
                .strip_prefix(crates)
                .expect("under the crates directory")
                .to_string_lossy()
                .into_owned();
            (file, text)
        })
        .filter(|(file, _)| file != THIS)
        .collect()
}

/// A command that loses the port `smix()` set asks 22087 or 28080 of this
/// machine unless it is given another, so every drop sets a port again in
/// the same chain or is listed with its reason, its count and its callers.
#[test]
fn no_test_command_drops_the_port_nobody_listens_on() {
    let files = walked();
    let mut by_line = 0;
    let mut by_name = 0;
    let mut kept_found = vec![0; KEPT.len()];
    let mut unlisted = Vec::new();
    let mut defaults = Vec::new();
    for (file, text) in &files {
        let drops: Vec<Drop> = Drop::ALL
            .into_iter()
            .filter(|d| !(file == THE_BINARY && *d == Drop::Started))
            .collect();
        let code = code_only(text);
        by_name += drops.iter().map(|d| d.counted(&code)).sum::<usize>();
        for site in sites(text, &drops) {
            by_line += 1;
            if site.set_again {
                continue;
            }
            match KEPT
                .iter()
                .position(|k| k.file == file && k.function == site.function)
            {
                Some(entry) => kept_found[entry] += 1,
                None => unlisted.push(format!(
                    "{file}:{} {:?} in fn {}",
                    site.line, site.drop, site.function
                )),
            }
        }
        defaults.extend(defaults_set(text).iter().map(|l| format!("{file}:{l}")));
    }
    assert_eq!(
        by_line, by_name,
        "the line walk found {by_line} drops of {VARIABLE} and the call search {by_name}"
    );
    assert!(
        by_line > 0,
        "no drop of {VARIABLE} was found under {TREES:?}"
    );
    assert!(
        defaults.is_empty(),
        "these set {VARIABLE} to 22087 or 28080, a port of this machine:\n{}",
        defaults.join("\n")
    );
    assert!(
        unlisted.is_empty(),
        "these drop {VARIABLE} and set no port again, so the command may ask 22087 or \
         28080 of this machine; set a port again in the same chain, or list the function \
         in KEPT with the reason its command reaches no runner here:\n{}",
        unlisted.join("\n")
    );
    let wrong: Vec<String> = KEPT
        .iter()
        .zip(&kept_found)
        .filter_map(|(k, &found)| {
            let callers = named(&files, k.function);
            (found != k.drops || callers != k.named).then(|| {
                format!(
                    "{} fn {}: listed with {} drops and {} mentions, found {found} and \
                     {callers}; check the new ones against: {}",
                    k.file, k.function, k.drops, k.named, k.why
                )
            })
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
