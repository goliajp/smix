//! The commands the exit-code table names for 6 are the commands whose
//! lines the tests send to a port with no runner and hold to 6: the list in
//! the guide is read against that walk, so a command added to one and not
//! the other fails here.

use super::a_failure_says_whose_it_is::{
    files_that_resolve_a_runner_port, lines_that_ask_a_runner,
};
use super::runner_command_lines::{Paths, Placed, placed};

/// The guide's row for exit 6: how many commands it counts and the names
/// it lists, read from `From the commands that do their work through a
/// runner, <n> of them: <names>.`
fn listed_in_the_guide() -> (usize, Vec<String>) {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ai-guide/05-cli.md");
    let guide = std::fs::read_to_string(&path).expect("the guide reads");
    let row = guide
        .lines()
        .find(|l| l.starts_with("| 6 |"))
        .expect("the guide has a row for exit 6");
    let (_, rest) = row
        .split_once("From the commands that do their work through a runner, ")
        .expect("the row says which commands");
    let (count, rest) = rest.split_once(" of them: ").expect("the row counts them");
    let (names, _) = rest.split_once(". ").expect("the list ends a sentence");
    let names = names
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect();
    (count.parse().expect("a count in digits"), names)
}

/// Every command line the tests hold to exit 6 for a port with no runner.
fn walked_lines() -> Vec<Vec<&'static str>> {
    let mut lines: Vec<Vec<&str>> = lines_that_ask_a_runner()
        .into_iter()
        .map(<[&str]>::to_vec)
        .collect();
    let paths = Paths {
        out: "/out.json",
        baseline: "/baseline.json",
        flow: "/ok.yaml",
        shot: "/shot.png",
    };
    for (file, _) in files_that_resolve_a_runner_port() {
        match placed(&file, &paths) {
            Placed::Sent(sent) => lines.extend(sent),
            Placed::ByName | Placed::AsksNothing => {}
        }
    }
    lines
}

/// The guide's name a command line begins with, the longest of them.
fn named_by<'a>(line: &[&str], names: &'a [String]) -> Option<&'a String> {
    names
        .iter()
        .filter(|name| {
            let words: Vec<&str> = name.split(' ').collect();
            line.len() >= words.len() && line[..words.len()] == words[..]
        })
        .max_by_key(|name| name.len())
}

#[test]
fn the_guide_lists_for_exit_6_every_command_held_to_it_and_no_other() {
    let (count, names) = listed_in_the_guide();
    assert!(
        names.len() > 10,
        "only {} names were read: {names:?}",
        names.len()
    );
    let lines = walked_lines();
    let mut unnamed = Vec::new();
    let mut named = std::collections::BTreeSet::new();
    for line in &lines {
        match named_by(line, &names) {
            Some(name) => {
                named.insert(name.clone());
            }
            None => unnamed.push(line.join(" ")),
        }
    }
    assert_eq!(
        unnamed,
        Vec::<String>::new(),
        "held to 6 and not in the guide"
    );
    let unwalked: Vec<&String> = names.iter().filter(|n| !named.contains(*n)).collect();
    assert_eq!(
        unwalked,
        Vec::<&String>::new(),
        "in the guide and not held to 6"
    );
    // one command asks its runner two ways: for a phone's picture and for
    // where a window sits
    let screenshots = lines
        .iter()
        .filter(|l| l.starts_with(&["sim", "screenshot"]))
        .count();
    assert_eq!(screenshots, 2);
    assert_eq!(
        count,
        lines.len() - 1,
        "the guide's count is not the commands held to 6"
    );
    // the guide counts `authoring` as its five subcommands
    let authoring = lines.iter().filter(|l| l[0] == "authoring").count();
    assert_eq!(
        authoring, 5,
        "the guide says `authoring` has five subcommands"
    );
}
