//! What `--help` tells a reader to open or type must exist.
//!
//! `smix --help` sent readers to a master guide page that is not in the
//! repository, and showed `smix find --selector-id`, a flag `find` never
//! had. The guide checks read the guides, not the help text, so nothing
//! read these lines. The `smix run` flag table in the CLI reference had
//! the same gap: a `--trace-dir` row for a flag `run` does not take, and
//! an env column naming a variable bound to another program.

use super::documented_flags_exist::{commands_in, help_declares_flag, help_for};

fn workspace_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

fn doc_paths(help: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in help.split(|c: char| c.is_whitespace() || c == '`' || c == '(' || c == ')') {
        let word = word.trim_end_matches([',', '.', ';', ':']);
        if word.starts_with("docs/") && word.ends_with(".md") {
            out.push(word.to_string());
        }
    }
    out
}

#[test]
fn every_doc_the_help_names_exists() {
    let root = workspace_root();
    let mut checked = 0usize;
    let mut missing = Vec::new();
    for path in [&[][..], &["run"][..]] {
        let help = help_for(path).expect("help prints");
        for doc in doc_paths(&help) {
            checked += 1;
            if !root.join(&doc).is_file() {
                missing.push(format!(
                    "`smix {} --help` names {doc}, which does not exist",
                    path.join(" ")
                ));
            }
        }
    }
    assert!(
        checked > 0,
        "no docs/ path found in `smix --help` or `smix run --help` — this check is reading air"
    );
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

#[test]
fn every_command_the_help_shows_takes_its_flags() {
    let help = help_for(&[]).expect("smix --help prints");
    let commands: Vec<_> = commands_in(&help)
        .into_iter()
        .filter(|(_, flags, _)| !flags.is_empty())
        .collect();
    assert!(
        !commands.is_empty(),
        "no `smix <command> --<flag>` line in `smix --help` — this check is reading air"
    );
    let mut wrong = Vec::new();
    for (path, flags, _) in &commands {
        let refs: Vec<&str> = path.iter().map(String::as_str).collect();
        let Some(sub) = help_for(&refs) else {
            wrong.push(format!(
                "`smix --help` shows `smix {}`, which is not a command",
                path.join(" ")
            ));
            continue;
        };
        for flag in flags {
            if !help_declares_flag(&sub, flag) {
                wrong.push(format!(
                    "`smix --help` shows `smix {} --{flag}`, and --{flag} is not a `smix {}` flag",
                    path.join(" "),
                    path.join(" ")
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Rows of the first flag table after `smix run [FLAGS]` in the CLI reference.
fn run_table_rows(doc: &str) -> Vec<&str> {
    let start = doc
        .find("smix run [FLAGS]")
        .expect("05-cli.md has the `smix run [FLAGS]` section");
    doc[start..]
        .lines()
        .skip_while(|l| !l.starts_with("| `--"))
        .take_while(|l| l.starts_with('|'))
        .collect()
}

/// The lines of one option in clap's help, from its own line to the next option.
fn option_block(help: &str, flag: &str) -> Option<String> {
    let is_option = |l: &str| {
        let t = l.trim_start();
        l.len() - t.len() <= 6 && t.starts_with('-')
    };
    // the long description may show example command lines; options start after `Options:`
    let lines: Vec<&str> = help
        .lines()
        .skip_while(|l| l.trim_end() != "Options:")
        .collect();
    let at = lines
        .iter()
        .position(|l| is_option(l) && help_declares_flag(l, flag))?;
    let end = lines[at + 1..]
        .iter()
        .position(|l| is_option(l))
        .map_or(lines.len(), |n| at + 1 + n);
    Some(lines[at..end].join("\n"))
}

#[test]
fn the_run_flag_table_names_run_flags_and_their_env() {
    let doc = include_str!("../../../../docs/ai-guide/05-cli.md");
    let help = help_for(&["run"]).expect("smix run --help prints");
    let rows = run_table_rows(doc);
    assert!(
        rows.len() > 10,
        "read {} rows of the `smix run` flag table — expected more than 10",
        rows.len()
    );
    let mut wrong = Vec::new();
    for row in &rows {
        // `\|` inside a cell is a literal pipe, not a column
        let row = row.replace("\\|", "/");
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let (Some(name_cell), Some(env_cell)) = (cells.get(1), cells.get(2)) else {
            wrong.push(format!("cannot read row: {row}"));
            continue;
        };
        let flag: String = name_cell
            .trim_start_matches("`--")
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let Some(block) = option_block(&help, &flag) else {
            wrong.push(format!(
                "--{flag} is not a smix run flag (by its main name)"
            ));
            continue;
        };
        let env = env_cell.trim_matches('`');
        if env != "—" && !block.contains(&format!("[env: {env}=")) {
            wrong.push(format!(
                "the table binds --{flag} to {env}, and `smix run --help` does not"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The commands a help text lists, each with its one line.
fn commands_of(help: &str) -> Vec<(&str, &str)> {
    help.lines()
        .skip_while(|l| *l != "Commands:")
        .skip(1)
        .take_while(|l| !l.is_empty())
        .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
        .map(|l| l.trim().split_once(' ').unwrap_or((l.trim(), "")))
        .filter(|(name, _)| *name != "help")
        .collect()
}

#[test]
fn every_command_is_in_exactly_one_family() {
    let help = help_for(&[]).expect("smix --help prints");
    let commands: Vec<&str> = commands_of(&help).iter().map(|(name, _)| *name).collect();
    assert_eq!(commands.len(), 35, "{commands:?}");
    let families = help
        .split_once("Commands by family:")
        .expect("the help lists the commands by family")
        .1;
    let mut placed: Vec<&str> = families
        .lines()
        .filter(|l| l.starts_with("    "))
        .flat_map(|l| l.trim().split(", "))
        .collect();
    placed.sort_unstable();
    let mut wanted = commands;
    wanted.sort_unstable();
    assert_eq!(
        placed, wanted,
        "each command in one family, and no other name"
    );
}

#[test]
fn every_command_the_help_lists_is_described() {
    let mut walked = 0;
    for path in [&[][..], &["sim"], &["lease"], &["runner"]] {
        let help = help_for(path).expect("help prints");
        for (name, said) in commands_of(&help) {
            assert!(!said.trim().is_empty(), "`smix {} {name}`", path.join(" "));
            walked += 1;
        }
    }
    assert_eq!(walked, 92);
}

#[test]
fn the_printed_help_of_every_sim_command_on_a_device_says_where_it_works() {
    let sim = help_for(&["sim"]).expect("smix sim --help prints");
    let mut said = 0;
    for (name, _) in commands_of(&sim) {
        let help = help_for(&["sim", name]).expect("help prints");
        let below = commands_of(&help);
        let helps = match below.as_slice() {
            [] => vec![help.clone()],
            more => more
                .iter()
                .map(|(sub, _)| help_for(&["sim", name, sub]).expect("help prints"))
                .collect(),
        };
        said += helps.iter().filter(|h| h.contains("Works on: ")).count();
    }
    assert_eq!(said, 33);
}

#[test]
fn the_number_of_flow_verbs_is_the_table_s() {
    let help = help_for(&["run"]).expect("smix run --help prints");
    let said: Vec<usize> = help
        .lines()
        .filter_map(|l| l.split_once(" flow verbs"))
        .filter_map(|(before, _)| before.split(' ').next_back()?.parse().ok())
        .collect();
    assert_eq!(said, [smix_verbs::VERB_TABLE.len()]);
}
