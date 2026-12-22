//! A command sent with `--host` and stopped by a signal exits with the code
//! `smix run` gives for that signal: 130 for SIGINT, 143 for SIGTERM.

use super::a_scope_is_taken_in_turn::{machine, smix};
use super::every_command_answers_in_json::executable;
use std::io::BufRead;
use std::process::Stdio;

#[test]
fn a_host_command_stopped_by_a_signal_exits_with_that_signals_code() {
    let mut driven = 0;
    for (tag, signal, code) in [
        ("interrupted", libc::SIGINT, 130),
        ("terminated", libc::SIGTERM, 143),
        ("hung-up", libc::SIGHUP, 143),
    ] {
        let m = machine(&format!("host-stopped-{tag}"));
        let bin = tempfile::tempdir().expect("a temp dir is available in tests");
        executable(
            &bin.path().join("ssh"),
            "#!/bin/sh\n\
             case \"$4\" in\n\
             'rm -rf '*) exit 0;;\n\
             esac\n\
             echo started\n\
             sleep 1\n\
             echo listening\n\
             exec sleep 60\n",
        );
        let path = format!(
            "{}:{}",
            bin.path().display(),
            super::xcrun_stand_in::host_path()
        );
        let mut child = smix(&m, &["--host", "far-host", "sim", "list"])
            .env("PATH", path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("smix starts");
        let printed = std::io::BufReader::new(child.stdout.take().expect("its stdout"));
        assert!(
            printed
                .lines()
                .map_while(Result::ok)
                .any(|line| line == "listening"),
            "{tag}: the stand-in's lines did not come"
        );
        let pid = i32::try_from(child.id()).expect("a pid");
        // SAFETY: a plain kill(2) of the child started above and not yet waited for
        assert_eq!(unsafe { libc::kill(pid, signal) }, 0, "{tag}");
        let out = child.wait_with_output().expect("smix ends");
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{tag}: {said}");
        assert!(said.contains("smix: stopped;"), "{tag}: {said}");
        driven += 1;
    }
    assert_eq!(driven, 3);
}
