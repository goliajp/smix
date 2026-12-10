//! `--host` with `--json`: the answer is one object also when ssh ends
//! after the command over there has started. The command there may have
//! printed part of its object when the connection goes; passing that part
//! on and then printing a failure gave a caller two things on stdout, the
//! first of them not JSON.
//!
//! The `ssh` is a stand-in this test writes: it prints half an object for
//! the command and then ends the way a dropped connection does.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::executable;

/// How the stand-in `ssh` ends once it printed half an object.
const ENDINGS: [(&str, &str, i32, &str); 2] = [
    ("exits-255", "exit 255", 255, "ssh to far-host failed"),
    (
        "stopped-by-a-signal",
        "kill -TERM $$",
        1,
        "ssh to far-host was stopped by signal 15",
    ),
];

#[test]
fn ssh_that_ends_after_the_command_started_leaves_one_failure_object() {
    let mut driven = 0;
    for (tag, ending, code, message) in ENDINGS {
        let m = machine(&format!("host-two-objects-{tag}"));
        let bin = tempfile::tempdir().expect("a temp dir is available in tests");
        executable(
            &bin.path().join("ssh"),
            &format!(
                "#!/bin/sh\n\
                 case \"$4\" in\n\
                 'rm -rf '*) exit 0;;\n\
                 esac\n\
                 printf '{{\\n  \"ok\": true,\\n  \"devi'\n\
                 {ending}\n"
            ),
        );
        let path = format!(
            "{}:{}",
            bin.path().display(),
            std::env::var("PATH").expect("PATH is set")
        );
        let out = smix(&m, &["--host", "far-host", "sim", "list", "--json"])
            .env("PATH", path)
            .output()
            .expect("smix runs");
        assert_eq!(out.status.code(), Some(code), "{tag}: {}", text(&out));
        let said = super::a_json_answer_is_one_object::object(&out, tag);
        assert_eq!(said["ok"], false, "{tag}: {said}");
        assert_eq!(said["cause"], "host", "{tag}: {said}");
        assert_eq!(said["verb"], "sim list", "{tag}: {said}");
        assert_eq!(
            said["message"],
            format!("--host: {message}"),
            "{tag}: {said}"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("\"devi"),
            "{tag}: what the command over there had printed is not kept on stderr: {stderr}"
        );
        driven += 1;
    }
    assert_eq!(driven, ENDINGS.len());
    assert_eq!(driven, 2);
}
