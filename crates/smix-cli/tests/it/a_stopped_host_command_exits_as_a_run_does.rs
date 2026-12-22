//! A command sent with `--host` and stopped by a signal exits with the code
//! `smix run` gives for that signal: 130 for SIGINT, 143 for SIGTERM.

use super::a_scope_is_taken_in_turn::{machine, smix};
use super::every_command_answers_in_json::executable;
use std::process::Stdio;

/// Two are a terminal's Ctrl-C, which reaches ssh too: ssh ends by
/// itself, with its own 255, before smix has looked at the signal. The last is ssh passing on
/// how the command ended over there, which had answered nothing. Every time
/// smix waits for what stopping the command over there came to, and says so.
#[test]
fn a_host_command_stopped_by_a_signal_exits_with_that_signals_code() {
    let mut driven = 0;
    for (tag, signal, ssh_first, json, code) in [
        ("interrupted", libc::SIGINT, false, false, 130),
        ("terminated", libc::SIGTERM, false, false, 143),
        ("hung-up", libc::SIGHUP, false, false, 143),
        ("ctrl-c", libc::SIGINT, true, false, 130),
        ("ctrl-c-json", libc::SIGINT, true, true, 130),
        ("no-answer", libc::SIGTERM, false, true, 143),
    ] {
        // stopping the command ends ssh with the command's own 143
        let (began, ends_ssh) = if tag == "no-answer" {
            (":", "kill -USR1 $(cat \"$0.pid\");")
        } else {
            ("echo '{\"cut'", "")
        };
        let m = machine(&format!("host-stopped-{tag}"));
        let bin = tempfile::tempdir().expect("a temp dir is available in tests");
        executable(
            &bin.path().join("ssh"),
            &format!(
                "#!/bin/sh\n\
             case \"$4\" in\n\
             'rm -rf '*) exit 0;;\n\
             't() '*) {ends_ssh} sleep 1; : > \"$0.stopped\"; exit 3;;\n\
             esac\n\
             trap 'kill $!; exit 255' INT TERM\n\
             trap 'kill $!; exit 143' USR1\n\
             echo 'smix-host-pid 4242' >&2\n\
             {began}\n\
             sleep 1\n\
             sleep 60 >/dev/null 2>&1 &\n\
             echo $$ > \"$0.new\"; mv \"$0.new\" \"$0.pid\"\n\
             wait\n"
            ),
        );
        let path = format!(
            "{}:{}",
            bin.path().display(),
            super::xcrun_stand_in::host_path()
        );
        let child = smix(&m, &["--host", "far-host", "sim", "list"])
            .args(json.then_some("--json"))
            .env("PATH", path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("smix starts");
        let listening = bin.path().join("ssh.pid");
        let ssh: i32 = (0..1000)
            .find_map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(20));
                std::fs::read_to_string(&listening)
                    .ok()?
                    .trim()
                    .parse()
                    .ok()
            })
            .unwrap_or_else(|| panic!("{tag}: the stand-in did not start"));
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
        assert!(said.contains("stopped; the command on"), "{tag}: {said}");
        assert!(bin.path().join("ssh.stopped").exists(), "{tag}: {said}");
        assert!(
            said.contains("stopping pid 4242 on far-host"),
            "{tag}: {said}"
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        if json {
            let object: serde_json::Value =
                serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{tag}: {e} in {stdout}"));
            assert_eq!(object["cause"], "host", "{tag}: {stdout}");
            assert_eq!(said.contains("{\"cut"), ssh_first, "{tag}: {said}");
        } else {
            assert_eq!(stdout, "{\"cut\n", "{tag}");
        }
        driven += 1;
    }
    assert_eq!(driven, 6);
}
