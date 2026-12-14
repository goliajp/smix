//! Every command that resolves or reads a runner port is in one of four
//! lists, and the lists are counted.
//!
//! Exit 6 is for the commands that do their work through a runner: with
//! none answering there is nothing they can do. The commands that start,
//! stop or probe a runner keep their own answers, because a runner that is
//! not there is what they are for. A command that asks a runner only when
//! this machine records one for the device finishes without it and says
//! what was not read. A command that reads the recorded port and asks the
//! runner nothing has no runner to miss. The test that held the first list
//! to exit 6 walked source files, so a command added to a file it had
//! already placed joined no list and nothing said so; the commands that
//! read the recorded port were seen by no test at all.

use super::a_failure_says_whose_it_is::files_that_resolve_a_runner_port;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_refused_prints_the_failure_shape::dispatched_by;
use std::path::Path;

/// What a command does with a runner's port.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Runner {
    /// its work is a request to the runner: exit 6 when none answers
    Through,
    /// it starts, stops or probes one, and answers in its own way
    Runs,
    /// it asks the runner this machine records for the device, and
    /// finishes without one that does not answer
    WhenRecorded,
    /// it reads the recorded port and asks the runner nothing
    ReadsOnly,
}

/// The commands a family's dispatch file declares, as they are typed.
fn typed(family: &str) -> Vec<String> {
    dispatched_by(family)
        .iter()
        .map(|name| name.replace('_', "-"))
        .collect()
}

fn named(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// The commands `file` resolves a runner port for, what each does with
/// it, and how many times the file resolves one.
fn placed(file: &str) -> (Vec<String>, Runner, usize) {
    match file {
        "cmd/act.rs" => (typed("act"), Runner::Through, 14),
        // `tree` resolves in three places, the other three in one they share
        "cmd/screen.rs" => (typed("screen"), Runner::Through, 5),
        "cmd/authoring.rs" => (
            named(&[
                "authoring suggest",
                "authoring capture-taps",
                "authoring capture-tree",
                "authoring diff-tree",
                "authoring sample-tree",
            ]),
            Runner::Through,
            5,
        ),
        "orientation_cmd.rs" => (named(&["sim orientation"]), Runner::Through, 1),
        "notification_cmd.rs" => (named(&["sim notification tap"]), Runner::Through, 1),
        // a phone devicectl cannot capture is seen through its runner
        "cmd/sim_io.rs" => (named(&["sim screenshot"]), Runner::Through, 1),
        "cmd/run/batch.rs" => (named(&["run"]), Runner::Through, 1),
        // a runner that is not up is a finding it reports
        "main.rs" => (named(&["doctor"]), Runner::Runs, 1),
        // prints what this side holds and warns that no runner answered
        "cmd/diagnostic.rs" => (named(&["diagnostic dump"]), Runner::Runs, 1),
        // stops what is recorded on the port
        "cmd/machine.rs" => (named(&["down"]), Runner::Runs, 1),
        // start a runner with a recording session, and end both
        "cmd/capsule.rs" => (named(&["capsule up", "capsule down"]), Runner::Runs, 1),
        // restart, or watch and restart, a runner a record names: a port
        // with no record is refused by name, exit 1
        "cmd/runner.rs" => (
            named(&["runner cycle", "runner supervise"]),
            Runner::Runs,
            2,
        ),
        other => panic!(
            "{other} resolves a runner port and is in no list: say whether its commands do \
             their work through a runner (exit 6 when none answers) or start, stop or probe \
             one"
        ),
    }
}

/// The ways a source line reads the port this machine records for a
/// device, without resolving one to dial.
const READS: [&str; 2] = ["recorded_runner_port(", "refuse_beside_a_runner("];

/// The source files that read a recorded runner port, by how often.
fn files_that_read_a_recorded_port() -> Vec<(String, usize)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for (path, body) in super::source_tree::files(&root, "rs") {
        let file = path.strip_prefix(&root).unwrap().display().to_string();
        // an inline test module ends the file
        let prod = body
            .split("#[cfg(test)]\nmod tests {")
            .next()
            .expect("a first part");
        let sites = prod
            .lines()
            // where one of the two is declared is not a read
            .filter(|l| !l.contains(" fn "))
            .filter(|l| READS.iter().any(|call| l.contains(call)))
            .count();
        if sites > 0 {
            found.push((file, sites));
        }
    }
    found.sort();
    found
}

/// The commands `file` reads a recorded port for, what each does with it,
/// and how many times the file reads one. A file that only serves other
/// commands names none.
fn read_by(file: &str) -> (Vec<String>, Runner, usize) {
    match file {
        // what an app reads, beside the switches `simctl` or `adb` read
        "accessibility_cmd.rs" => (named(&["sim accessibility"]), Runner::WhenRecorded, 1),
        // whether a hardware keyboard is connected, beside the settings
        "settings_cmd/hardware_keyboard.rs" => (named(&["sim settings"]), Runner::WhenRecorded, 1),
        // where each notification shows, beside the delivered or posted list
        "notification_cmd.rs" => (named(&["sim notification list"]), Runner::WhenRecorded, 1),
        // the app's window, read after the launch
        "sim_launch/read_back.rs" => (named(&["sim launch"]), Runner::WhenRecorded, 1),
        // refuses a reboot beside a runner, and names the port in a refusal
        "keyboard_cmd.rs" => (named(&["sim keyboard"]), Runner::ReadsOnly, 2),
        // refuses what restarts SpringBoard beside a runner
        "permission_cmd.rs" => (named(&["sim permission"]), Runner::ReadsOnly, 1),
        // the wrapper every reader calls, and the refusal the two above call
        "runner_target.rs" => (Vec::new(), Runner::ReadsOnly, 2),
        // names the device whose runner is on a port a command dialled
        "runner_target/acted_on.rs" => (Vec::new(), Runner::ReadsOnly, 1),
        // names the device whose runner is on the port `capsule` was given
        "cmd/capsule.rs" => (Vec::new(), Runner::ReadsOnly, 1),
        other => panic!(
            "{other} reads the runner port this machine records and is in no list: say \
             whether its commands ask that runner for something they finish without, or \
             read the port and ask nothing"
        ),
    }
}

/// The `runner` subcommands its dispatch file matches, as they are typed.
fn runner_subcommands() -> Vec<String> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cmd/runner.rs");
    let text = std::fs::read_to_string(&source).expect("the runner dispatch file");
    text.lines()
        .filter_map(|l| l.strip_prefix("        RunnerAction::"))
        .map(|rest| {
            let name: String = rest
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect();
            format!("runner {}", name.to_lowercase())
        })
        .collect()
}

/// Whether a `runner` subcommand starts, stops or reaches a runner
/// (`Some`), or handles the runner's package and has no port (`None`).
/// `up`, `down` and `forward` take their port without the functions the
/// scan above looks for, so they are placed from the dispatch itself.
fn runner_subcommand(command: &str) -> Option<Runner> {
    match command {
        "runner up" | "runner down" | "runner forward" | "runner cycle" | "runner supervise" => {
            Some(Runner::Runs)
        }
        "runner install" | "runner uninstall" => None,
        other => panic!(
            "`{other}` is a runner subcommand in no list: say whether it starts, stops or \
             reaches a runner, or has no runner port at all"
        ),
    }
}

#[test]
fn every_command_that_resolves_a_runner_port_is_in_one_of_four_counted_lists() {
    let m = machine("through-or-runs");
    let mut lists: Vec<(String, Runner)> = Vec::new();
    for (file, sites) in files_that_resolve_a_runner_port() {
        let (commands, runner, expected) = placed(&file);
        assert_eq!(
            sites, expected,
            "{file} resolves a runner port in {sites} places, not {expected}: a command \
             there may be in no list ({commands:?} are placed)"
        );
        lists.extend(commands.into_iter().map(|c| (c, runner)));
    }
    let mut readers = 0;
    for (file, sites) in files_that_read_a_recorded_port() {
        let (commands, runner, expected) = read_by(&file);
        assert_eq!(
            sites, expected,
            "{file} reads a recorded runner port in {sites} places, not {expected}: a \
             command there may be in no list ({commands:?} are placed)"
        );
        lists.extend(commands.into_iter().map(|c| (c, runner)));
        readers += 1;
    }
    assert_eq!(readers, 9);
    let subcommands = runner_subcommands();
    assert_eq!(subcommands.len(), 7, "{subcommands:?}");
    let mut without_a_port = 0;
    for command in subcommands {
        match runner_subcommand(&command) {
            Some(runner) if lists.contains(&(command.clone(), runner)) => {}
            Some(runner) => lists.push((command, runner)),
            None => without_a_port += 1,
        }
    }
    assert_eq!(without_a_port, 2);

    let of = |runner: Runner| -> Vec<&str> {
        lists
            .iter()
            .filter(|(_, r)| *r == runner)
            .map(|(c, _)| c.as_str())
            .collect()
    };
    // the act family and the screen family, read from their dispatch files
    assert_eq!(typed("act").len(), 14);
    assert_eq!(typed("screen").len(), 4);
    assert_eq!(of(Runner::Through).len(), 27, "{:?}", of(Runner::Through));
    // seven that resolve a port, and `runner up`, `runner down`, `runner forward`
    assert_eq!(of(Runner::Runs).len(), 10, "{:?}", of(Runner::Runs));
    assert_eq!(
        of(Runner::WhenRecorded),
        [
            "sim accessibility",
            "sim notification list",
            "sim settings",
            "sim launch"
        ]
    );
    assert_eq!(of(Runner::ReadsOnly), ["sim keyboard", "sim permission"]);
    let mut exist = 0;
    for (i, (command, _)) in lists.iter().enumerate() {
        assert!(
            lists[..i].iter().all(|(other, _)| other != command),
            "{command} is in two lists"
        );
        let mut line: Vec<&str> = command.split(' ').collect();
        line.push("--help");
        let out = smix(&m, &line).output().expect("smix runs");
        assert_eq!(
            out.status.code(),
            Some(0),
            "`smix {command}` is listed and is not a command: {}",
            text(&out)
        );
        exist += 1;
    }
    assert_eq!(exist, 43);
    std::fs::remove_dir_all(&m).unwrap();
}
