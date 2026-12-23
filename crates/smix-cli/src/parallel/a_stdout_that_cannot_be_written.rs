//! `run --parallel --json` with a stdout every write to fails: the children
//! are stopped and waited for before smix exits 1, so none outlives it.
//!
//! The run under test is this test again, in a process of its own whose
//! fd 1 is `/dev/full` (Linux only), so that the children are fakes this
//! test writes and their pids can be read afterwards.

use super::run_parallel;
use std::os::fd::AsRawFd;
use std::path::Path;

const RUN_HERE: &str = "SMIX_TEST_PARALLEL_STDOUT_DIR";

/// The run under test: two fake children, one that prints a line.
fn run_in(dir: &Path) -> ! {
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("Linux has /dev/full");
    // SAFETY: dup2 of a descriptor this process opened onto its own stdout
    let moved = unsafe { libc::dup2(full.as_raw_fd(), 1) };
    assert_eq!(moved, 1, "{}", std::io::Error::last_os_error());
    let shards = [
        ("A".to_string(), vec!["a.yaml".to_string()]),
        ("B".to_string(), vec!["b.yaml".to_string()]),
    ];
    let code = run_parallel(
        &dir.join("child"),
        &shards,
        &[],
        ("SMIX_RUN_METRO_LOG".into(), "{}".into()),
        true,
    );
    panic!("run_parallel returned {code} with a stdout that cannot be written")
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only asks whether the pid exists
    unsafe { libc::kill(pid, 0) == 0 }
}

#[test]
fn stops_its_children_before_it_exits_1() {
    if let Some(dir) = std::env::var_os(RUN_HERE) {
        run_in(Path::new(&dir));
    }
    let dir = tempfile::tempdir().expect("a temp dir is available in tests");
    // argv: run <flow> --device <udid>; each says its pid, A prints a
    // line, and both wait half a minute unless stopped. The pid file is
    // renamed into place: a child stopped between the shell's open and its
    // write would otherwise leave an empty one
    let child = dir.path().join("child");
    std::fs::write(
        &child,
        "#!/bin/sh\necho $$ > \"$0.$4.part\" && mv \"$0.$4.part\" \"$0.$4.pid\"\n[ \"$4\" = A ] && echo '{}'\nexec sleep 30\n",
    )
    .expect("write the fake child");
    let made = std::process::Command::new("chmod")
        .args(["755"])
        .arg(&child)
        .status()
        .expect("chmod runs");
    assert!(made.success(), "{made}");
    let name = concat!(module_path!(), "::stops_its_children_before_it_exits_1");
    let name = name.split_once("::").map_or(name, |(_, rest)| rest);
    // stderr in a file: a child left running would hold a pipe open, and
    // this would wait for it to end by itself
    let stderr_at = dir.path().join("stderr");
    let status = std::process::Command::new(std::env::current_exe().expect("this test's binary"))
        .args(["--exact", name, "--test-threads=1", "--nocapture"])
        .env(RUN_HERE, dir.path())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::fs::File::create(&stderr_at).expect("a file for stderr"))
        .status()
        .expect("the run under test starts");
    let stderr = std::fs::read_to_string(&stderr_at).expect("stderr was written to its file");
    let mut pids = Vec::new();
    for udid in ["A", "B"] {
        // B may be stopped before it says its pid
        if let Ok(said) = std::fs::read_to_string(dir.path().join(format!("child.{udid}.pid"))) {
            pids.push(said.trim().parse::<i32>().expect("a pid"));
        }
    }
    let left: Vec<i32> = pids.iter().copied().filter(|p| alive(*p)).collect();
    for pid in &left {
        // SAFETY: a fake child this test wrote, by the pid it said
        unsafe {
            libc::kill(*pid, libc::SIGKILL);
        }
    }
    assert!(
        !pids.is_empty(),
        "the child that prints never ran:\n{stderr}"
    );
    assert!(
        left.is_empty(),
        "children {left:?} of {pids:?} outlived smix:\n{stderr}"
    );
    assert!(
        stderr.contains("error: stdout could not be written: No space left on device"),
        "{stderr}"
    );
    assert_eq!(status.code(), Some(1), "{stderr}");
}
