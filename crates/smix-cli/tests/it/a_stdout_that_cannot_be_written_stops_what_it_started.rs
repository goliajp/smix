//! A stdout that cannot be written, while smix hands on the output of the
//! ssh it started for `--host`: ssh is stopped, and smix exits 1 with the
//! same sentence as anywhere else. Linux only, for `/dev/full`. The
//! children of `run --parallel` are held to the same where they are
//! started, beside `run_parallel`.

use super::a_scope_is_taken_in_turn::{machine, smix};
use super::a_stdout_that_cannot_be_written::{says_so, unwritable};
use super::every_command_answers_in_json::executable;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// `smix` run to its end, or stopped by its own handle and failed after a
/// minute, with stderr in a file: a process it left running would hold a
/// piped stderr open and the test would wait on it too.
fn ended(mut smix: Command, dir: &std::path::Path) -> Output {
    let stderr = dir.join("stderr");
    let file = std::fs::File::create(&stderr).expect("a file for stderr");
    let mut child = smix
        .stdin(Stdio::null())
        .stdout(unwritable())
        .stderr(file)
        .spawn()
        .expect("smix runs");
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        let looked = Instant::now();
        if let Some(status) = child.try_wait().expect("smix can be waited for") {
            break status;
        }
        if looked > deadline {
            child.kill().expect("smix can be stopped");
            child.wait().expect("smix ends");
            panic!(
                "smix ran past a minute: {}",
                std::fs::read_to_string(&stderr).unwrap_or_default()
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    Output {
        status,
        stdout: Vec::new(),
        stderr: std::fs::read(&stderr).expect("stderr was written to its file"),
    }
}

#[test]
fn a_line_handed_on_from_another_host_exits_1_and_stops_ssh() {
    let m = machine("stdout-unwritable-host");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    // prints a line for the command, then waits half a minute unless stopped
    executable(
        &bin.path().join("ssh"),
        "#!/bin/sh\n\
         case \"$4\" in\n\
         'rm -rf '*) exit 0;;\n\
         esac\n\
         echo 'a line'\n\
         exec sleep 30\n",
    );
    let path = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").expect("PATH is set")
    );
    let mut command = smix(&m, &["--host", "far-host", "sim", "list"]);
    command.env("PATH", path);
    let began = Instant::now();
    let out = ended(command, bin.path());
    says_so(&out, "--host sim list");
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "smix waited {:?} for an ssh it should have stopped",
        began.elapsed()
    );
}
