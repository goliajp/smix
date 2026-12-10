//! Every command that resolves a runner port is in one of two lists, and
//! the lists are counted.
//!
//! Exit 6 is for the commands that do their work through a runner: with
//! none answering there is nothing they can do. The commands that start,
//! stop or probe a runner keep their own answers, because a runner that is
//! not there is what they are for. The test that held the first list to
//! exit 6 walked source files, so a command added to a file it had already
//! placed joined neither list and nothing said so.

use super::a_failure_says_whose_it_is::files_that_resolve_a_runner_port;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_refused_prints_the_failure_shape::dispatched_by;

/// What a command does with the runner port it resolved.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Runner {
    /// its work is a request to the runner: exit 6 when none answers
    Through,
    /// it starts, stops or probes one, and answers in its own way
    Runs,
}

/// The commands a family's dispatch file declares, as they are typed.
fn typed(family: &str) -> Vec<String> {
    dispatched_by(family)
        .iter()
        .map(|name| name.replace('_', "-"))
        .collect()
}

/// The commands `file` resolves a runner port for, what each does with
/// it, and how many times the file resolves one.
fn placed(file: &str) -> (Vec<String>, Runner, usize) {
    let named = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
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
            "{other} resolves a runner port and is in neither list: say whether its \
             commands do their work through a runner (exit 6 when none answers) or \
             start, stop or probe one"
        ),
    }
}

#[test]
fn every_command_that_resolves_a_runner_port_goes_through_one_or_runs_one() {
    let m = machine("through-or-runs");
    let (mut through, mut runs) = (Vec::new(), Vec::new());
    for (file, sites) in files_that_resolve_a_runner_port() {
        let (commands, runner, expected) = placed(&file);
        assert_eq!(
            sites, expected,
            "{file} resolves a runner port in {sites} places, not {expected}: a command \
             there may be in neither list ({commands:?} are placed)"
        );
        match runner {
            Runner::Through => through.extend(commands),
            Runner::Runs => runs.extend(commands),
        }
    }
    // the act family and the screen family, read from their dispatch files
    assert_eq!(typed("act").len(), 14);
    assert_eq!(typed("screen").len(), 4);
    assert_eq!(through.len(), 27, "{through:?}");
    assert_eq!(runs.len(), 7, "{runs:?}");
    for command in &runs {
        assert!(!through.contains(command), "{command} is in both lists");
    }
    let mut exist = 0;
    for command in through.iter().chain(&runs) {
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
    assert_eq!(exist, 34);
    std::fs::remove_dir_all(&m).unwrap();
}
