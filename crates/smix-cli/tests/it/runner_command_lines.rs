//! The command lines of the commands outside the act and screen families
//! that resolve a runner port, by the source file that resolves it.

use super::a_device_change_is_read_back::APP;
use super::a_simulator_change_is_read_back::SIMULATOR;
use super::every_command_answers_in_json::EMULATOR;

/// The files a command line names, each made by the caller.
pub(super) struct Paths<'a> {
    pub(super) out: &'a str,
    pub(super) baseline: &'a str,
    pub(super) flow: &'a str,
    pub(super) shot: &'a str,
}

/// What the commands of one file that resolves a runner port are held to.
pub(super) enum Placed<'a> {
    /// Walked by name, and held to the whole failure, with the act and
    /// screen families.
    ByName,
    /// They start, stop or look for a runner and ask it for nothing the
    /// command is for.
    AsksNothing,
    /// The command lines that ask the runner, one a site.
    Sent(Vec<Vec<&'a str>>),
}

/// How the commands of `file` are held; a file this does not name panics
/// until it is placed.
pub(super) fn placed<'a>(file: &str, p: &Paths<'a>) -> Placed<'a> {
    Placed::Sent(match file {
        "cmd/act.rs" | "cmd/screen.rs" => return Placed::ByName,
        // `doctor` reports a runner that is not up as a finding,
        // `diagnostic dump` prints what this side holds and warns, `down`,
        // `capsule` and `runner cycle` / `supervise` end or start one
        "main.rs" | "cmd/diagnostic.rs" | "cmd/machine.rs" | "cmd/capsule.rs" | "cmd/runner.rs" => {
            return Placed::AsksNothing;
        }
        // a phone devicectl cannot capture is seen through its runner, and
        // an Android runner says where a window sits
        "cmd/sim_io.rs" => vec![
            vec!["sim", "screenshot", "--device", "phone", p.shot],
            vec![
                "sim",
                "screenshot",
                "--device",
                EMULATOR,
                "--window",
                p.shot,
            ],
        ],
        "cmd/authoring.rs" => vec![
            vec!["authoring", "suggest", "Sign In"],
            vec!["authoring", "capture-tree", p.out],
            vec!["authoring", "capture-taps", "--output", p.out],
            vec!["authoring", "diff-tree", p.baseline],
            vec!["authoring", "sample-tree", p.out, "--duration-ms", "300"],
        ],
        // a simulator: an emulator is laid through its console first
        "orientation_cmd.rs" => vec![vec![
            "sim",
            "orientation",
            "landscape",
            "--device",
            SIMULATOR,
        ]],
        "notification_cmd.rs" => vec![vec![
            "sim",
            "notification",
            "tap",
            "--device",
            EMULATOR,
            "--app",
            APP,
            "--title",
            "Order",
        ]],
        "cmd/run/batch.rs" => vec![vec!["run", "--platform", "android", p.flow]],
        other => panic!(
            "{other} resolves a runner port and this test does not say whether its \
             commands ask that runner for anything: give it a command line, so it is \
             held to the code too"
        ),
    })
}
