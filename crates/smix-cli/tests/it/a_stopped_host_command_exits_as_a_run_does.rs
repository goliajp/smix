//! A command sent with `--host` and stopped by a signal exits with the code
//! `smix run` gives for that signal: 130 for SIGINT, 143 for SIGTERM.

use super::a_scope_is_taken_in_turn::{machine, smix};
use super::every_command_answers_in_json::executable;
use std::io::BufRead;
use std::process::Stdio;

/// The last is a terminal's Ctrl-C, which reaches ssh too: ssh ends by
/// itself, with its own 255, before smix has looked at the signal.
#[test]
fn a_host_command_stopped_by_a_signal_exits_with_that_signals_code() {
    let mut driven = 0;
    for (tag, signal, ssh_first, code) in [
        ("interrupted", libc::SIGINT, false, 130),
        ("terminated", libc::SIGTERM, false, 143),
        ("hung-up", libc::SIGHUP, false, 143),
        ("ctrl-c", libc::SIGINT, true, 130),
    ] {
        let m = machine(&format!("host-stopped-{tag}"));
        let bin = tempfile::tempdir().expect("a temp dir is available in tests");
        executable(
            &bin.path().join("ssh"),
            "#!/bin/sh\n\
             case \"$4\" in\n\
             'rm -rf '*) exit 0;;\n\
             esac\n\
             trap 'kill $!; exit 255' INT TERM\n\
             echo started\n\
             sleep 1\n\
             sleep 60 >/dev/null 2>&1 &\n\
             echo \"listening $$\"\n\
             wait\n",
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
        let ssh: i32 = printed
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix("listening ")?.parse().ok())
            .unwrap_or_else(|| panic!("{tag}: the stand-in's lines did not come"));
        if ssh_first {
            // SAFETY: a plain kill(2) of the stand-in, which smix still waits for
            assert_eq!(unsafe { libc::kill(ssh, signal) }, 0, "{tag}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let pid = i32::try_from(child.id()).expect("a pid");
        // SAFETY: a plain kill(2) of the child started above and not yet waited for
        assert_eq!(unsafe { libc::kill(pid, signal) }, 0, "{tag}");
        let out = child.wait_with_output().expect("smix ends");
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{tag}: {said}");
        assert!(said.contains("smix: stopped;"), "{tag}: {said}");
        driven += 1;
    }
    assert_eq!(driven, 4);
}
