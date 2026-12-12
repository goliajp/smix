//! A command line written for smix 26 is refused in one sentence that names
//! the old spelling and the new one.
//!
//! 27 keeps one spelling for each meaning. A script written for 26 would
//! otherwise meet clap's "unexpected argument" and a usage block, which
//! says what is wrong and not what to type instead. Every row of the table
//! the binary answers from is run here with the command line the row
//! carries: exit 2, that sentence and nothing else on stderr, and nothing
//! written anywhere — the refusal reads the command line and the
//! environment only.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

#[allow(
    dead_code,
    reason = "the binary matches on every column; this reads the sample and the sentence"
)]
#[path = "../../src/legacy/table.rs"]
mod table;

use smix_adb::wait::Deadline;
use table::{GONE_COMMANDS, Kind, ROWS, Row};

struct Said {
    code: Option<i32>,
    stderr: String,
    left: Vec<PathBuf>,
}

pub(super) fn walk(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .flat_map(|e| {
            let p = e.path();
            let mut v = walk(&p);
            v.push(p);
            v
        })
        .collect()
}

/// Run `smix <args>` with its home, machine directory and working
/// directory in a fresh tree, and report what it said and left there.
fn smix(args: &[&str], env: &[(&str, &str)]) -> Said {
    let env: Vec<(&str, &OsStr)> = env.iter().map(|(k, v)| (*k, OsStr::new(v))).collect();
    smix_with(args, &env)
}

fn smix_with(args: &[&str], env: &[(&str, &OsStr)]) -> Said {
    let root = tempfile::tempdir().expect("a directory for the run");
    let out = tempfile::tempdir().expect("a directory for what it prints");
    let (home, machine, cwd) = (
        root.path().join("home"),
        root.path().join("machine"),
        root.path().join("cwd"),
    );
    for dir in [&home, &machine, &cwd] {
        std::fs::create_dir(dir).expect("create");
    }
    let stderr_path = out.path().join("stderr");
    let mut child = super::the_smix_binary::smix()
        .args(args)
        .env_clear()
        .env(
            "ANDROID_ADB_SERVER_PORT",
            super::the_smix_binary::adb_server(),
        )
        .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", &home)
        .env("SMIX_MACHINE_DIR", &machine)
        // nothing listens on port 1, so a binary that accepts the line reaches no runner
        .env("SMIX_RUNNER_PORT", "1")
        .envs(env.iter().copied())
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(out.path().join("stdout")).expect("stdout file"))
        .stderr(std::fs::File::create(&stderr_path).expect("stderr file"))
        .spawn()
        .expect("smix starts");
    let deadline = Deadline::after(Duration::from_secs(30));
    let status = loop {
        let look = deadline.look();
        if let Some(status) = child.try_wait().expect("wait") {
            break status;
        }
        if deadline.passed_by(look) {
            child.kill().expect("kill");
            child.wait().expect("reap");
            panic!(
                "`smix {}` was still running after 30 s; a refusal prints one line and exits",
                args.join(" ")
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let left = walk(root.path())
        .into_iter()
        .filter(|p| ![&home, &machine, &cwd].contains(&p))
        .collect();
    Said {
        code: status.code(),
        stderr: std::fs::read_to_string(&stderr_path).expect("stderr"),
        left,
    }
}

/// Why `row` was not answered with its sentence, if it was not.
fn not_refused(row: &Row) -> Option<String> {
    let args: Vec<&str> = row.sample.split(' ').collect();
    let env: Vec<(&str, &str)> = match row.kind {
        Kind::Env { .. } => vec![(row.old, "legacy-device")],
        Kind::Option | Kind::Positional { .. } | Kind::Command => Vec::new(),
    };
    let said = smix(&args, &env);
    let line = format!("`smix {}`", row.sample);
    if said.code != Some(2) {
        return Some(format!(
            "{line} exited {:?}, not 2: the 26 spelling `{}` of `smix {}` is not refused. stderr:\n{}",
            said.code, row.old, row.path, said.stderr
        ));
    }
    if said.stderr != format!("{}\n", row.sentence) {
        return Some(format!(
            "{line} did not say the sentence for `{}` of `smix {}`, and nothing else.\n  wanted: {}\n  stderr: {}",
            row.old, row.path, row.sentence, said.stderr
        ));
    }
    if !said.left.is_empty() {
        return Some(format!("{line} left files behind: {:?}", said.left));
    }
    None
}

#[test]
fn every_26_spelling_is_refused_with_its_own_sentence() {
    assert_eq!(ROWS.len(), 121, "rows in the table of 26 spellings");
    let wrong: Vec<String> = ROWS.iter().filter_map(not_refused).collect();
    assert!(
        wrong.is_empty(),
        "{} of {} rows:\n{}",
        wrong.len(),
        ROWS.len(),
        wrong.join("\n")
    );
}

#[test]
fn a_command_that_is_gone_is_refused_without_any_of_its_old_flags() {
    assert_eq!(GONE_COMMANDS.len(), 10, "commands that are gone");
    let wrong: Vec<String> = GONE_COMMANDS.iter().filter_map(not_refused).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_sentence_names_the_old_spelling_and_says_what_to_use() {
    let mut wrong = Vec::new();
    for row in ROWS.iter().chain(GONE_COMMANDS) {
        let s = row.sentence;
        let shaped = s.starts_with("error: ")
            && s.contains(" is gone in smix 27; use ")
            && !s.contains('\n');
        if !shaped {
            wrong.push(format!("not in the one shape: {s}"));
        }
        let old = row.old.trim_start_matches("--");
        if !s.contains(old) {
            wrong.push(format!("does not name `{}`: {s}", row.old));
        }
        if !row.sample.starts_with(row.path) {
            wrong.push(format!(
                "the sample `{}` is not a `smix {}` line",
                row.sample, row.path
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn sentence(path: &str, old: &str) -> &'static str {
    ROWS.iter()
        .find(|r| r.path == path && r.old == old)
        .map(|r| r.sentence)
        .unwrap_or_else(|| panic!("no row for `{old}` of `smix {path}`"))
}

/// Three 26 lines whose words clap could take for something else: the
/// device of `sim settings` reads as a setting, and the device and app of
/// `sim launch` and `sim exec` sit where trailing arguments go.
#[test]
fn an_old_line_clap_could_read_another_way_is_still_refused() {
    let lines: [(&[&str], &str); 3] = [
        (
            &["sim", "settings", "legacy-device", "appearance=dark"],
            sentence("sim settings", "DEVICE"),
        ),
        (
            &["sim", "launch", "legacy-device", "com.example.legacy"],
            sentence("sim launch", "DEVICE"),
        ),
        (
            &[
                "sim",
                "exec",
                "legacy-device",
                "status_bar",
                "override",
                "--time",
                "9:41",
            ],
            sentence("sim exec", "DEVICE"),
        ),
    ];
    for (args, want) in lines {
        let said = smix(args, &[]);
        assert_eq!(
            said.code,
            Some(2),
            "smix {}: {}",
            args.join(" "),
            said.stderr
        );
        assert_eq!(said.stderr, format!("{want}\n"), "smix {}", args.join(" "));
        assert!(said.left.is_empty(), "left behind: {:?}", said.left);
    }
}

/// A 27 line that is wrong for its own reasons gets clap's words, not a
/// sentence about 26: the table answers only for what it lists.
#[test]
fn a_27_mistake_is_not_called_a_26_spelling() {
    let lines: [&[&str]; 4] = [
        &["sim", "boot"],
        &["sim", "boot", "--device", "legacy-device", "--no-such-flag"],
        &["tap", "id:legacy", "--runner-port", "not-a-port"],
        &["swipe", "--direction", "down", "--no-such-flag"],
    ];
    for args in lines {
        let said = smix(args, &[]);
        assert_eq!(
            said.code,
            Some(2),
            "smix {}: {}",
            args.join(" "),
            said.stderr
        );
        assert!(
            !said.stderr.contains("is gone in smix 27"),
            "smix {} was answered as a 26 spelling:\n{}",
            args.join(" "),
            said.stderr
        );
    }
}

/// `SMIX_UDID` filled `--device` in 26. A run that names its device does
/// not read it, so it is not refused for a variable it never used.
#[test]
fn the_old_variable_is_refused_only_where_it_would_have_been_read() {
    for args in [
        &[
            "run",
            "--device",
            "legacy-device",
            "--check",
            "/nonexistent/flow.yaml",
        ][..],
        &["sim", "list", "--registered"][..],
    ] {
        let said = smix(args, &[("SMIX_UDID", "legacy-device")]);
        assert!(
            !said.stderr.contains("SMIX_UDID"),
            "smix {} was refused for SMIX_UDID:\n{}",
            args.join(" "),
            said.stderr
        );
    }
    let said = smix(
        &["run", "--check", "/nonexistent/flow.yaml"],
        &[
            ("SMIX_UDID", "legacy-device"),
            ("SMIX_DEVICE", "legacy-device"),
        ],
    );
    assert!(
        !said.stderr.contains("SMIX_UDID"),
        "SMIX_DEVICE was set, so SMIX_UDID was not what filled --device:\n{}",
        said.stderr
    );
}

/// The refusal asks only whether the old variable is set: a value that is
/// not UTF-8 is still a 26 script's variable, and is named the same way.
#[cfg(unix)]
#[test]
fn the_old_variable_is_refused_whatever_bytes_it_holds() {
    use std::os::unix::ffi::OsStrExt;
    let said = smix_with(
        &["run", "/nonexistent/flow.yaml"],
        &[("SMIX_UDID", OsStr::from_bytes(b"legacy-\xffdevice"))],
    );
    assert_eq!(said.code, Some(2), "{}", said.stderr);
    assert_eq!(said.stderr, format!("{}\n", sentence("run", "SMIX_UDID")));
    assert!(said.left.is_empty(), "left behind: {:?}", said.left);
}
