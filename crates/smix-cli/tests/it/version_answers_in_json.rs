//! `smix --version` is read by scripts: the text line begins `smix <semver>`,
//! and with `--json` it is one object.
//!
//! clap answers `--version` the moment it reads it, so a `--json` after it
//! was never read and one before it was refused as unknown: a script asking
//! for the object got the text line and exit 0.

use std::process::{Command, Output};

fn smix(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_smix"))
        .args(args)
        .output()
        .expect("the binary runs")
}

fn said(out: &Output) -> String {
    format!(
        "exit {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// The one line `smix <args>` prints, having exited 0.
fn line(args: &[&str]) -> String {
    let out = smix(args);
    assert_eq!(out.status.code(), Some(0), "smix {args:?}: {}", said(&out));
    let text = String::from_utf8(out.stdout.clone()).expect("utf-8");
    assert_eq!(text.lines().count(), 1, "smix {args:?}: {}", said(&out));
    assert!(text.ends_with('\n'), "smix {args:?}: {}", said(&out));
    text.trim_end_matches('\n').to_string()
}

#[test]
fn the_text_line_begins_with_smix_and_the_version() {
    let prefix = format!("smix {}", env!("CARGO_PKG_VERSION"));
    let mut read = 0;
    for args in [&["--version"][..], &["-V"], &["--owner", "qa", "--version"]] {
        let line = line(args);
        let rest = line
            .strip_prefix(&prefix)
            .unwrap_or_else(|| panic!("smix {args:?} printed {line:?}, not \"{prefix}…\""));
        // the version ends where the prefix does: `smix 27.0.0` is not the start of `smix 27.0.01`
        assert!(
            rest.is_empty() || rest.starts_with(' '),
            "smix {args:?}: {rest:?} follows the version in {line:?}"
        );
        read += 1;
    }
    assert_eq!(read, 3);
}

/// The commit the text line names, `None` where the build does not know it.
fn commit_of_the_text_line() -> Option<String> {
    let line = line(&["--version"]);
    let commit = line
        .split_once(" (")
        .and_then(|(_, rest)| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("{line:?} names no commit in parentheses"));
    (commit != "commit unknown").then(|| commit.to_string())
}

#[test]
fn version_with_json_is_one_object_wherever_json_is_typed() {
    let expected = serde_json::json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "commit": commit_of_the_text_line(),
        "wireSchema": { "supports": smix_runner_wire::WIRE_SCHEMA_SUPPORTED },
        "runnerSources": {
            "ios": smix_runner_sources::version_stamp(),
            "android": smix_runner_sources::android_version_stamp(),
        },
    });
    let orders: [&[&str]; 7] = [
        &["--version", "--json"],
        &["-V", "--json"],
        &["--json", "--version"],
        &["--json", "-V"],
        &["--owner", "qa", "--version", "--json"],
        &["--json", "--owner", "qa", "--version"],
        &["--host", "nowhere.invalid", "--json", "--version"],
    ];
    for args in orders {
        let out = smix(args);
        assert_eq!(out.status.code(), Some(0), "smix {args:?}: {}", said(&out));
        let object: serde_json::Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("smix {args:?} printed no JSON ({e}): {}", said(&out)));
        assert_eq!(object, expected, "smix {args:?}");
        assert!(out.stderr.is_empty(), "smix {args:?}: {}", said(&out));
    }
}

#[test]
fn json_is_not_taken_where_no_command_and_no_version_is_asked() {
    // `--version` is the root's flag only, and `--json` alone names no command.
    // this test held the first two lines to an empty stdout; they print the
    // failure every refused line prints, since a caller that asked for an
    // object had nothing to branch on, with the group or `null` for `verb`
    let refused: [(&[&str], &str, serde_json::Value); 3] = [
        (&["--json"], "'--json'", serde_json::Value::Null),
        (&["sim", "--json"], "'--json'", "sim".into()),
        (
            &["sim", "boot", "--version", "--json"],
            "'--version'",
            "sim boot".into(),
        ),
    ];
    for (args, named, verb) in refused {
        let out = smix(args);
        assert_eq!(out.status.code(), Some(2), "smix {args:?}: {}", said(&out));
        let failure: serde_json::Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("smix {args:?} printed no object ({e}): {}", said(&out)));
        assert_eq!(failure["ok"], false, "{failure}");
        assert_eq!(failure["verb"], verb, "{failure}");
        assert_eq!(failure["cause"], "flow", "{failure}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains(&format!("unexpected argument {named}")),
            "smix {args:?}: {}",
            said(&out)
        );
    }
}
