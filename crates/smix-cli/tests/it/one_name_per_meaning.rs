//! One meaning has one name on every command.
//!
//! The device was a positional on some commands and `--device` on others,
//! the runner's port was `--port` here and `--runner-port` there, the app
//! was `--bundle`, `--bundle-id`, `--app-id` or a positional, and a
//! duration was seconds, minutes or milliseconds depending on the command.
//! This walks every leaf command the binary offers and reads its help, so
//! a new command cannot bring an old name back.

use super::documented_flags_exist::help_for;

/// The names under `Commands:` in one help text, without clap's own `help`.
fn subcommands(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|l| !l.starts_with("Commands:"))
        .skip(1)
        .take_while(|l| l.starts_with(' '))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| *name != "help")
        .filter(|name| name.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
        .map(str::to_string)
        .collect()
}

/// Every leaf command with its help text.
pub(super) fn leaves() -> Vec<(Vec<String>, String)> {
    let mut out = Vec::new();
    let mut stack: Vec<Vec<String>> = vec![Vec::new()];
    while let Some(path) = stack.pop() {
        let refs: Vec<&str> = path.iter().map(String::as_str).collect();
        let help = help_for(&refs).unwrap_or_else(|| panic!("smix {} --help", path.join(" ")));
        let subs = subcommands(&help);
        if subs.is_empty() {
            out.push((path, help));
            continue;
        }
        for sub in subs {
            let mut next = path.clone();
            next.push(sub);
            stack.push(next);
        }
    }
    out.sort();
    out
}

/// The positional names under `Arguments:`, without their brackets.
fn positionals(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|l| l.trim_end() != "Arguments:")
        .skip(1)
        .take_while(|l| l.trim_end() != "Options:")
        .filter(|l| l.len() - l.trim_start().len() == 2)
        .filter_map(|l| l.split_whitespace().next())
        .map(|name| {
            name.trim_matches(|c| matches!(c, '<' | '>' | '[' | ']' | '.'))
                .to_string()
        })
        .collect()
}

/// Each long option under `Options:` with the lines that describe it.
fn long_options(help: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in help
        .lines()
        .skip_while(|l| l.trim_end() != "Options:")
        .skip(1)
    {
        let t = line.trim_start();
        if line.len() - t.len() <= 6 && t.starts_with('-') {
            let long = t
                .split([' ', ','])
                .find_map(|w| w.strip_prefix("--"))
                .map(|w| w.trim_end_matches(|c: char| !c.is_ascii_alphanumeric()));
            if let Some(long) = long {
                out.push((long.to_string(), format!("{line}\n")));
                continue;
            }
        }
        if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

pub(super) fn has_long(help: &str, name: &str) -> bool {
    long_options(help).iter().any(|(long, _)| long == name)
}

fn help_of<'a>(leaves: &'a [(Vec<String>, String)], path: &str) -> &'a str {
    leaves
        .iter()
        .find(|(p, _)| p.join(" ") == path)
        .map(|(_, help)| help.as_str())
        .unwrap_or_else(|| panic!("`smix {path}` is not a leaf command"))
}

const GONE_POSITIONALS: &[&str] = &["DEVICE", "BUNDLE_ID", "DIRECTION"];

const GONE_OPTIONS: &[&str] = &[
    "port",
    "udid",
    "for",
    "bundle",
    "bundle-id",
    "app-id",
    "timeout",
    "wait",
    "max-wait",
    "idle",
    "duration",
    "duration-secs",
    "gate-signal-timeout",
];

/// An old name that is still there: `lease acquire --wait` is a switch,
/// not a duration.
const STILL_THERE: &[(&str, &str)] = &[("lease acquire", "--wait")];

/// Commands 26 had and 27 does not, each answered by another command.
const GONE: &[&str] = &[
    "init",
    "sim migrate",
    "run-script",
    "authoring tap-record",
    "authoring record",
    "session state",
    "runner list",
    "runner list-sessions",
    "lease list",
    "lease owner",
    "sim appearance",
];

#[test]
fn the_binary_offers_exactly_the_leaf_commands_27_has() {
    let leaves = leaves();
    let names: Vec<String> = leaves.iter().map(|(p, _)| p.join(" ")).collect();
    let still: Vec<&&str> = GONE
        .iter()
        .filter(|gone| names.iter().any(|n| n == *gone))
        .collect();
    assert!(still.is_empty(), "still a command: {still:?}");
    // 26 had 107: nine of them are gone, and the two `authoring` ones in
    // the list above came back under new names
    assert_eq!(GONE.len(), 11);
    assert_eq!(leaves.len(), 98, "leaf commands: {names:?}");
    for there in ["authoring capture-taps", "authoring sample-tree"] {
        assert!(
            names.iter().any(|n| n == there),
            "`smix {there}` is not a command"
        );
    }
}

#[test]
fn no_leaf_command_keeps_an_old_name() {
    let leaves = leaves();
    let mut old = Vec::new();
    let mut excused = 0usize;
    for (path, help) in &leaves {
        let path = path.join(" ");
        for name in positionals(help) {
            if !GONE_POSITIONALS.contains(&name.as_str()) {
                continue;
            }
            if STILL_THERE.contains(&(path.as_str(), format!("<{name}>").as_str())) {
                excused += 1;
            } else {
                old.push(format!("`smix {path}` still takes the positional <{name}>"));
            }
        }
        for (long, _) in long_options(help) {
            if !GONE_OPTIONS.contains(&long.as_str()) {
                continue;
            }
            if STILL_THERE.contains(&(path.as_str(), format!("--{long}").as_str())) {
                excused += 1;
            } else {
                old.push(format!("`smix {path}` still takes --{long}"));
            }
        }
    }
    assert!(old.is_empty(), "{}", old.join("\n"));
    assert_eq!(
        excused,
        STILL_THERE.len(),
        "an old name listed as still there is gone; take it off the list"
    );
}

#[test]
fn every_runner_port_reads_the_same_variable() {
    let leaves = leaves();
    let mut seen = 0usize;
    let mut unbound = Vec::new();
    for (path, help) in &leaves {
        let path = path.join(" ");
        for (long, body) in long_options(help) {
            if long != "runner-port" {
                continue;
            }
            seen += 1;
            let bound = body.contains("[env: SMIX_RUNNER_PORT=");
            // `sim register --runner-port` records a port for the device; it
            // does not dial one, and a variable left set in the shell must
            // not be written into the registry
            if (path == "sim register") == bound {
                unbound.push(format!("smix {path}"));
            }
        }
    }
    assert_eq!(seen, 37, "commands with --runner-port");
    assert!(
        unbound.is_empty(),
        "--runner-port and SMIX_RUNNER_PORT disagree on: {unbound:?}"
    );
}

/// Port 0 names no runner. Typed or exported, it is refused before the
/// command starts, in the same words.
#[test]
fn a_runner_port_of_zero_is_refused_typed_or_exported() {
    let home = tempfile::tempdir().expect("tempdir");
    let cases: [(&[&str], Option<&str>); 2] = [
        (&["find", "id:x", "--runner-port", "0"], None),
        (&["find", "id:x"], Some("0")),
    ];
    for (args, exported) in cases {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_smix"));
        cmd.args(args)
            .current_dir(home.path())
            .env("SMIX_MACHINE_DIR", home.path())
            .env("HOME", home.path())
            .env_remove("SMIX_RUNNER_PORT");
        if let Some(port) = exported {
            cmd.env("SMIX_RUNNER_PORT", port);
        }
        let out = cmd.output().expect("run smix");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?} SMIX_RUNNER_PORT={exported:?}\n{err}"
        );
        assert!(
            err.contains("0 is not a runner port: give one from 1 to 65535"),
            "{args:?} SMIX_RUNNER_PORT={exported:?}\n{err}"
        );
    }
}

#[test]
fn the_renamed_and_the_new_flags_are_there() {
    let leaves = leaves();
    let mut missing = Vec::new();
    for (path, flag) in [
        ("sim create", "profile"),
        ("runner forward", "device-port"),
        ("authoring propose", "bundle-dir"),
        ("describe", "platform"),
        ("system-popups", "platform"),
        ("system-popup-action", "platform"),
        ("runner cycle", "device"),
        ("swipe", "direction"),
        ("run", "gate-signal-timeout-ms"),
        ("wait-for", "timeout-ms"),
        ("sim log", "timeout-ms"),
        ("sim boot", "wait-ms"),
        ("sim budget", "wait-ms"),
        ("lease acquire", "max-wait-ms"),
        ("lease acquire", "idle-ms"),
        ("authoring capture-taps", "duration-ms"),
        ("authoring sample-tree", "duration-ms"),
        ("status", "device"),
        ("status", "all"),
        ("run", "junit"),
        ("run", "json"),
        ("sim push", "via"),
    ] {
        if !has_long(help_of(&leaves, path), flag) {
            missing.push(format!("`smix {path}` has no --{flag}"));
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
    assert!(
        !has_long(help_of(&leaves, "sim create"), "device"),
        "`smix sim create --device` is still there beside --profile"
    );
    assert!(
        !has_long(help_of(&leaves, "run"), "format"),
        "`smix run --format` is still there beside --json and --junit"
    );
    assert!(
        !has_long(help_of(&leaves, "sim boot"), "no-window"),
        "`smix sim boot --no-window` is still there"
    );
}

#[test]
fn run_reads_the_device_from_the_variable_named_after_its_flag() {
    let leaves = leaves();
    let help = help_of(&leaves, "run");
    let device = long_options(help)
        .into_iter()
        .find(|(long, _)| long == "device")
        .map(|(_, body)| body)
        .expect("`smix run` takes --device");
    assert!(
        device.contains("[env: SMIX_DEVICE="),
        "`smix run --device` is not bound to SMIX_DEVICE:\n{device}"
    );
    assert!(
        !help.contains("SMIX_UDID"),
        "`smix run --help` still names SMIX_UDID"
    );
}
