//! A stdout that cannot be written ends smix with exit 1 and a sentence.
//!
//! A reader that left (a broken pipe) is not this: smix stops writing and
//! the work decides the exit code. Any other write error used to be std's
//! panic, exit 101 with a Rust message. Here stdout is `/dev/full`, where
//! every write fails with "No space left on device". Linux only: macOS has
//! no `/dev/full`, and std treats a write to a descriptor not open for
//! writing as written, so a read-only file is no stand-in.

use super::a_device_change_is_read_back::{Host, listed};
use super::every_command_answers_in_json::EMULATOR;
use std::io::Write;
use std::process::{Command, Output, Stdio};

/// A stdout every write to fails.
pub(super) fn unwritable() -> Stdio {
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full");
    Stdio::from(full.expect("Linux has /dev/full"))
}

pub(super) fn says_so(out: &Output, what: &str) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("panicked"),
        "{what}: smix panicked:\n{stderr}"
    );
    assert!(
        stderr.contains("error: stdout could not be written: No space left on device"),
        "{what}: stderr does not say stdout could not be written:\n{stderr}"
    );
    assert_eq!(out.status.code(), Some(1), "{what}: stderr:\n{stderr}");
}

#[test]
fn a_plain_print_exits_1() {
    let dir = tempfile::tempdir().expect("a temp dir is available in tests");
    let mut child = Command::new(env!("CARGO_BIN_EXE_smix"))
        .arg("migrate")
        .env("SMIX_MACHINE_DIR", dir.path())
        .stdin(Stdio::piped())
        .stdout(unwritable())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the smix binary this test was built with runs");
    let mut stdin = child.stdin.take().expect("stdin was piped");
    stdin
        .write_all(b"appId: com.example.app\n---\n- tapOn: \"row\"\n")
        .expect("smix reads stdin");
    drop(stdin);
    let out = child.wait_with_output().expect("smix exits");
    says_so(&out, "migrate");
}

#[test]
fn a_relayed_log_line_exits_1() {
    let host = Host::with_adb(
        "stdout-unwritable-log",
        &format!("{}\n*logcat*) echo 'I/one: a line'; exit 0;;", listed()),
    );
    let out = host
        .command(&["sim", "log", "--device", EMULATOR, "--json"])
        .stdout(unwritable())
        .output()
        .expect("smix runs");
    says_so(&out, "sim log --json");
}

#[test]
fn a_relayed_parallel_line_exits_1() {
    let dir = tempfile::tempdir().expect("a temp dir is available in tests");
    let mut flows = Vec::new();
    for name in ["a.yaml", "b.yaml"] {
        let at = dir.path().join(name);
        std::fs::write(&at, "appId: smix.parallel.test\n---\n- launchApp\n").expect("write flow");
        flows.push(at);
    }
    let out = Command::new(env!("CARGO_BIN_EXE_smix"))
        .arg("run")
        .args(&flows)
        .args([
            "--parallel",
            "2",
            "--device",
            "FAKE-UDID-1",
            "--also-device",
            "FAKE-UDID-2",
        ])
        // no runner on either: each child prints its failed flow and ends
        .args(["--retry", "1", "--json"])
        .env("SMIX_MACHINE_DIR", dir.path())
        .stdout(unwritable())
        .output()
        .expect("smix runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("smix run --parallel: sim FAKE-UDID-1"),
        "the parallel path was not taken:\n{stderr}"
    );
    says_so(&out, "run --parallel --json");
}

#[test]
fn a_screenshot_written_to_stdout_exits_1() {
    let host = Host::with_adb(
        "stdout-unwritable-shot",
        &format!("{}\n*screencap*) printf 'a picture';;", listed()),
    );
    let out = host
        .command(&["sim", "screenshot", "--device", EMULATOR, "-"])
        .stdout(unwritable())
        .output()
        .expect("smix runs");
    says_so(&out, "sim screenshot -");
}
