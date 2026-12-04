#!/usr/bin/env python3
"""The platform-verb gate can still go red after the dispatch leaves `main.rs`.

A fixture crate laid out the way the split lays it out: `RunnerAction` in
`args/runner.rs`, `main.rs` forwarding the whole action in one line,
`cmd/mod.rs` routing two leaves to `cmd/machine.rs` and the rest to
`cmd/runner.rs`, where each arm calls a function next to it. Cases:

  - that layout → clean, every variant has its arm;
  - one arm's function no longer resolves a device → red, naming the verb;
  - no dispatch arm anywhere → red, "fewer than";
  - a verb dispatched in two files → red, naming both places.
"""

import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "a-verb-does-not-assume-a-platform.py")

ARGS = """\
#[derive(clap::Subcommand, Debug)]
pub enum RunnerAction {
    /// Bring a runner up.
    Up { device: String },
    /// Take it down.
    Down { device: String },
    /// Forward a port.
    Forward { device: String, port: u16 },
    /// Restart it.
    Cycle { device: String },
    /// Watch it.
    Supervise { runner_port: u16 },
    /// List runners.
    List { prune: bool },
}
"""

MAIN = """\
mod args;
mod cmd;

async fn run(cli: Cli) -> Result<ExitCode, CliError> {
    match cli.cmd {
        Cmd::Runner { action } => cmd::runner(action).await,
        Cmd::Doctor => Ok(ExitCode::SUCCESS),
    }
}
"""

ROUTE = """\
pub(crate) mod machine;
pub(crate) mod runner;

pub(crate) async fn runner(action: RunnerAction) -> Result<ExitCode, CliError> {
    match action {
        a @ (RunnerAction::List { .. } | RunnerAction::Cycle { .. }) => machine::run(a).await,
        a => runner::run(a).await,
    }
}
"""

RUNNER = """\
pub(super) async fn run(action: RunnerAction) -> Result<ExitCode, CliError> {
    match action {
        RunnerAction::Up { device } => up(device).await,
        RunnerAction::Down { device } => down(device).await,
        RunnerAction::Forward { device, port } => forward(device, port).await,
        RunnerAction::Supervise { runner_port } => supervise(runner_port).await,
        _ => unreachable!("cmd::runner routes the other verbs elsewhere"),
    }
}

async fn up(device: String) -> Result<ExitCode, CliError> {
    let udid = resolve_device(&device)?;
    bring_up(&udid)
}

async fn down(device: String) -> Result<ExitCode, CliError> {
    let udid = resolve_device(&device)?;
    take_down(&udid)
}

async fn forward(device: String, port: u16) -> Result<ExitCode, CliError> {
    let udid = resolve_device(&device)?;
    tunnel(&udid, port)
}

async fn supervise(runner_port: u16) -> Result<ExitCode, CliError> {
    // the supervisor follows xcodebuild only
    tail_xcodebuild(runner_port)
}
"""

MACHINE = """\
pub(super) async fn run(action: RunnerAction) -> Result<ExitCode, CliError> {
    match action {
        RunnerAction::List { prune } => {
            let leases = smix_capsule::runner::machine_leases()?;
            list(leases, prune)
        }
        RunnerAction::Cycle { device } => {
            let udid = resolve_device(&device)?;
            cycle(&udid)
        }
        _ => unreachable!("cmd::runner routes the other verbs elsewhere"),
    }
}
"""

COMPLETE = {
    "args/runner.rs": ARGS,
    "main.rs": MAIN,
    "cmd/mod.rs": ROUTE,
    "cmd/runner.rs": RUNNER,
    "cmd/machine.rs": MACHINE,
}


def with_(name, before, after):
    files = dict(COMPLETE)
    assert before in files[name], f"fixture edit no longer applies: {before!r}"
    files[name] = files[name].replace(before, after, 1)
    return files


CASES = [
    ("the split layout", COMPLETE, 0, ["clean — 6 runner verbs"]),
    ("an arm's function stops resolving the device",
     with_("cmd/runner.rs", "    let udid = resolve_device(&device)?;\n    tunnel", "    let udid = device;\n    tunnel"),
     1, ["`runner forward` dispatches into one platform's path"]),
    ("no dispatch arm anywhere",
     {**COMPLETE, "cmd/runner.rs": "pub(super) async fn run() {}\n", "cmd/machine.rs": "pub(super) async fn run() {}\n"},
     1, ["fewer than"]),
    ("a verb dispatched in two files",
     with_("cmd/runner.rs", "        RunnerAction::Up { device } => up(device).await,\n",
           "        RunnerAction::Up { device } => up(device).await,\n"
           "        RunnerAction::List { prune } => list(prune).await,\n"),
     1, ["`runner list` is dispatched in 2 places", "crates/smix-cli/src/cmd/machine.rs:3",
         "crates/smix-cli/src/cmd/runner.rs:4"]),
]


def run(files):
    with tempfile.TemporaryDirectory() as root:
        for rel, text in files.items():
            path = os.path.join(root, "crates", "smix-cli", "src", rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(text)
        return subprocess.run([sys.executable, GATE, root], capture_output=True, text=True)


failures = []
for name, files, want, markers in CASES:
    r = run(files)
    out = r.stdout + r.stderr
    if r.returncode != want or "Traceback" in out:
        failures.append(f"{name}: expected rc={want}, got rc={r.returncode}\n{out}")
    for m in markers:
        if m not in out:
            failures.append(f"{name}: verdict says nothing about {m!r}\n{out}")

if failures:
    print("a-verb-does-not-assume-a-platform.test: FAILED")
    for f in failures:
        print(f"  - {f}")
    sys.exit(1)
print(f"a-verb-does-not-assume-a-platform.test: {len(CASES)} cases pass")
