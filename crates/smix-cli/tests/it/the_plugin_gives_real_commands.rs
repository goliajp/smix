//! The commands the plugin and the MCP server hand to an agent are ones the
//! CLI has.
//!
//! A skill is read by an agent that types what it says, and a guard's
//! refusal names the command to use instead. A spelling a release took away
//! fails there, far from the change that took it away.

use super::a_command_as_typed::{commands_in, judged};
use super::documented_flags_exist::help_for;
use super::one_name_per_meaning::subcommands;
use std::path::{Path, PathBuf};

const SKILLS: [&str; 3] = ["author", "diagnose", "drive"];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every file in `dir`, and below it, with this ending.
fn files(dir: &str, ending: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(repository().join(dir)).expect("a directory") {
        let entry = entry.expect("an entry");
        let path = format!("{dir}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            found.extend(files(&path, ending));
        } else if path.ends_with(ending) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// `smix sim boot|erase` and `smix fill/find` as the commands they stand for.
fn each_way(command: &str) -> Vec<String> {
    let words: Vec<&str> = command.split(' ').collect();
    let choice = words.iter().position(|word| {
        word.contains(['|', '/'])
            && word
                .split(['|', '/'])
                .all(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
    });
    let Some(at) = choice else {
        return vec![command.to_string()];
    };
    words[at]
        .split(['|', '/'])
        .flat_map(|word| {
            let mut one = words.clone();
            one[at] = word;
            each_way(&one.join(" "))
        })
        .collect()
}

/// How a command stands in a text.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stands {
    /// Between quotes, on a line of a code block, after `CLI:`, or where a
    /// line that is no comment starts or a pipe leads to it.
    Whole,
    /// In the middle of a sentence, where nothing says where it ends.
    Loose,
}

/// Every `smix …` in `text` with its line: `smix`, however the text goes on
/// to its next word, where that is a command or the whole is quoted.
fn given(text: &str, names: &[String]) -> Vec<(usize, Stands, String)> {
    let mut found = Vec::new();
    let mut fenced = false;
    let mut block_lines = Vec::new();
    for line in text.split_inclusive('\n') {
        let fence = line.trim_start().starts_with("```");
        fenced ^= fence;
        block_lines.push(fenced && !fence);
    }
    for (at, _) in text.match_indices("smix") {
        let before = &text[..at];
        let after = &text[at + "smix".len()..];
        let part_of_a_word = before.ends_with(|c: char| {
            c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '@' | '~')
        });
        if part_of_a_word || !after.starts_with(char::is_whitespace) {
            continue;
        }
        let line = before.matches('\n').count();
        let quote = before.chars().last().filter(|c| matches!(c, '`' | '\''));
        let of_its_line = before.rsplit('\n').next().expect("a line");
        let quoted = quote.and_then(|q| after.split_once(q));
        let rest = match quoted {
            Some((inside, _)) => joined(inside),
            None => joined(&carried(after)),
        };
        let first = rest.split(' ').next().unwrap_or_default();
        let first = first.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        // `fill/find` and `boot|erase`
        let first = first.split(['|', '/']).next().unwrap_or_default();
        let stands = if quoted.is_some() || block_lines[line] || of_its_line.ends_with("CLI: ") {
            Stands::Whole
        } else if !names.iter().any(|name| name == first) {
            // smix the tool, in a sentence
            continue;
        } else if of_its_line.trim().is_empty() || of_its_line.ends_with("| ") {
            Stands::Whole
        } else {
            Stands::Loose
        };
        for command in each_way(&format!("smix {rest}")) {
            found.push((line + 1, stands, command));
        }
    }
    found
}

/// The rest of a line, and the lines a `\\` at its end carries it over.
fn carried(text: &str) -> String {
    let mut out = String::new();
    // where `smix` ends its line, the next holds its first word
    let text = text.trim_start();
    for line in text.lines() {
        match line.strip_suffix('\\') {
            Some(more) => out.push_str(more),
            None => {
                out.push_str(line);
                break;
            }
        }
    }
    out
}

/// The words of `text`, without a comment's marker at the start of a line.
fn joined(text: &str) -> String {
    text.lines()
        .map(|line| line.trim_start().trim_start_matches(['/', '#', '!']))
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches('\\')
        .to_string()
}

/// The variables smix 26 read and 27 refuses, from the table that refuses
/// them.
fn gone_variables() -> Vec<&'static str> {
    include_str!("../../src/legacy/table.rs")
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("env "))
        .filter_map(|line| line.split('"').nth(3))
        .collect()
}

#[test]
fn a_command_is_read_however_it_is_written() {
    let text = "```bash\n\
                smix run a.yaml \\\n  --device d\n\
                PORT=1 smix tree # all of it\n\
                ```\n\
                /// CLI: smix find\n\
                say `smix\n/// sim list` or 'smix sim boot|erase --device d'\n\
                then | smix guard lifecycle\n\
                \"see \\\n   smix runner cycle\"\n\
                then smix run --port 1 again\n\
                smix is a tool, smix-mcp and .smix run too\n";
    let names = ["run", "tree", "guard", "runner"].map(String::from);
    let read: Vec<String> = given(text, &names)
        .into_iter()
        .map(|(line, stands, command)| match stands {
            Stands::Whole => format!("{line} {command}"),
            Stands::Loose => format!("{line} {command} (loose)"),
        })
        .collect();
    assert_eq!(
        read,
        [
            "2 smix run a.yaml --device d",
            "4 smix tree # all of it",
            "6 smix find",
            "7 smix sim list",
            "8 smix sim boot --device d",
            "8 smix sim erase --device d",
            "9 smix guard lifecycle",
            "11 smix runner cycle\"",
            "12 smix run --port 1 again (loose)",
        ]
    );
}

#[test]
fn a_26_spelling_is_refused_though_its_flags_exist() {
    let wrong = |command: &str| {
        let [typed] = &commands_in(command)[..] else {
            panic!("{command}");
        };
        judged(typed).expect_err(command).join("; ")
    };
    for (command, lacks) in [
        ("smix sim launch dev com.example.app", "without --device"),
        ("smix sim exec dev listapps", "without --device"),
        ("smix fill --device <serial>", "fewer positional"),
        ("smix sim list --json extra", "more positional"),
        ("smix sim boot --device", "--device` is given no value"),
        ("smix authoring generate -x out.yaml", "generate -x"),
    ] {
        assert!(wrong(command).contains(lacks), "{}", wrong(command));
    }
    assert_eq!(gone_variables(), ["SMIX_UDID"]);
}

#[test]
fn every_command_the_plugin_and_the_server_give_is_one_the_cli_has() {
    let skills = SKILLS.map(|name| format!("plugin/skills/{name}/SKILL.md"));
    assert_eq!(files("plugin/skills", ".md"), skills);
    let mut places = skills.to_vec();
    places.extend(files("plugin/scripts", ".sh"));
    places.extend(files("crates/smix-mcp/src", ".rs"));
    places.push("docs/ai-guide/11-mcp.md".into());

    let names = subcommands(&help_for(&[]).expect("smix has a help"));
    let gone = gone_variables();
    let (mut read, mut messages) = (0, 0);
    let mut bogus = Vec::new();
    for place in places {
        let text = std::fs::read_to_string(repository().join(&place)).expect("a text file");
        for (at, line) in text.lines().enumerate() {
            let set = |name: &&&str| line.contains(&format!("{name}=")) && line.contains(" smix ");
            for name in gone.iter().filter(set) {
                bogus.push(format!("{place}:{}: {name} is gone", at + 1));
            }
        }
        let commands = given(&text, &names);
        assert!(
            !commands.is_empty() || !place.starts_with("plugin/skills"),
            "{place} gives no command"
        );
        for (line, stands, command) in commands {
            // the name a script's own messages begin with
            if command.starts_with("smix plugin: ") {
                messages += 1;
                continue;
            }
            if stands == Stands::Loose {
                bogus.push(format!("{place}:{line}: `{command}` stands without quotes"));
                continue;
            }
            read += 1;
            let [typed] = &commands_in(&command)[..] else {
                bogus.push(format!("{place}:{line}: `{command}` names no command"));
                continue;
            };
            if let Err(wrong) = judged(typed) {
                bogus.extend(wrong.iter().map(|w| format!("{place}:{line}: {w}")));
            }
        }
    }
    assert!(
        bogus.is_empty(),
        "not in the CLI:\n  {}",
        bogus.join("\n  ")
    );
    assert_eq!((read, messages), (130, 1));
}
