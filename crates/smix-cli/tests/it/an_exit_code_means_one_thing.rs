//! Each exit code of `smix` says one thing, whichever command exits with it.
//!
//! A script that ran flow after flow stopped on 7, "somebody else holds the
//! device". A scope somebody else held came back as 3 from a device command,
//! which is also what a failed step exits with, and as 75 from `lease
//! acquire`; a flow file that did not parse came back as 2, which is also a
//! mistyped flag. These drive the real binary into every one of those that
//! needs no device, against a machine directory of their own.

use super::a_scope_is_taken_in_turn::{machine, run, smix, text};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

const OK: i32 = 0;
/// The command ran and did not do what was asked.
const FAILED: i32 = 1;
/// The command line was refused before anything ran.
const USAGE: i32 = 2;
/// The flow file is not one smix can run.
const FLOW_INVALID: i32 = 4;
/// Nothing answered on the runner's port.
const NO_RUNNER: i32 = 6;
/// What a held scope exited with before it shared the code of a held device.
const WAS_BUSY: u8 = 75;
/// What a refusal exited with before, the code of a failed step.
const STEP_FAILED: u8 = 3;

const DEVICE: &str = "emulator-5998";

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Every `const NAME: u8 = N;` under the crate's sources: file, name, value.
fn u8_consts() -> Vec<(String, String, u8)> {
    let root = src();
    let mut out = Vec::new();
    for (path, body) in super::source_tree::files(&root, "rs") {
        for line in body.lines() {
            let Some((decl, value)) = line.split_once(": u8 = ") else {
                continue;
            };
            let Some(name) = decl.trim().rsplit(' ').next() else {
                continue;
            };
            if !decl.contains("const ") {
                continue;
            }
            let value = value.trim_end_matches(';').parse().unwrap_or_else(|e| {
                panic!("{}: `{line}` is not a u8 constant: {e}", path.display())
            });
            let file = path.strip_prefix(&root).unwrap().display().to_string();
            out.push((file, name.to_string(), value));
        }
    }
    out
}

/// The code for "somebody else holds it", read from where it is declared.
fn held() -> i32 {
    let declared: Vec<_> = u8_consts()
        .into_iter()
        .filter(|(_, name, _)| name == "EXIT_CODE")
        .collect();
    assert_eq!(declared.len(), 1, "one EXIT_CODE: {declared:?}");
    i32::from(declared[0].2)
}

fn code(o: &Output) -> i32 {
    o.status
        .code()
        .unwrap_or_else(|| panic!("no exit code: {}", text(o)))
}

fn held_scope(tag: &str) -> super::scratch::Scratch {
    let m = machine(tag);
    for args in [
        &["lease", "scope", "s", "--device", DEVICE][..],
        &["lease", "acquire", "--scope", "s", "--holder", "a"],
    ] {
        let o = run(&m, args);
        assert_eq!(code(&o), OK, "{args:?}: {}", text(&o));
    }
    m
}

#[test]
fn somebody_else_holding_it_is_one_code_from_every_command() {
    let m = held_scope("exit-held");
    let asked: [(&[&str], &str); 4] = [
        (
            &["lease", "acquire", "--scope", "s", "--holder", "b"],
            "held by a",
        ),
        (
            &[
                "lease",
                "acquire",
                "--scope",
                "s",
                "--holder",
                "c",
                "--wait",
                "--max-wait-ms",
                "300",
            ],
            "place 1",
        ),
        (&["lease", "scope", "s", "--remove"], "held by a"),
        (
            &["sim", "frontmost", "--device", DEVICE],
            "SMIX_LEASE_HOLDER is not set",
        ),
    ];
    let mut refused = 0;
    for (args, says) in asked {
        let o = run(&m, args);
        assert_eq!(code(&o), held(), "{args:?}: {}", text(&o));
        assert!(text(&o).contains(says), "{args:?}: {}", text(&o));
        refused += 1;
    }
    let other = smix(&m, &["sim", "frontmost", "--device", DEVICE])
        .env("SMIX_LEASE_HOLDER", "b")
        .output()
        .unwrap();
    assert_eq!(code(&other), held(), "{}", text(&other));
    assert_eq!(refused, 4);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn a_lifecycle_step_outside_smix_is_refused_with_the_same_code() {
    let m = machine("exit-guard");
    let judge = |command: &str| {
        let mut child = smix(&m, &["guard", "lifecycle"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(command.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let o = judge("xcrun simctl boot A1B2C3D4-1111-2222-3333-444455556666");
    assert_eq!(code(&o), held(), "{}", text(&o));
    assert!(text(&o).contains("smix fence:"), "{}", text(&o));
    let o = judge("xcrun simctl list devices");
    assert_eq!(code(&o), OK, "{}", text(&o));
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn renewing_a_scope_one_does_not_hold_is_a_failure_and_not_a_refusal() {
    let m = held_scope("exit-renew");
    let o = run(&m, &["lease", "renew", "--scope", "s", "--holder", "b"]);
    assert_eq!(code(&o), FAILED, "{}", text(&o));
    assert!(text(&o).contains("b does not hold s"), "{}", text(&o));
    let o = run(&m, &["lease", "renew", "--scope", "s", "--holder", "a"]);
    assert_eq!(code(&o), OK, "{}", text(&o));
    std::fs::remove_dir_all(&m).unwrap();
}

/// A port nothing listens on: taken from the system, then given back.
fn free_port() -> String {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    l.local_addr().unwrap().port().to_string()
}

fn check(m: &Path, dir: &Path, flow: &str) -> Output {
    smix(m, &["run", "--check", flow])
        .current_dir(dir)
        .output()
        .unwrap()
}

fn run_flow(m: &Path, dir: &Path, flow: &str) -> Output {
    let port = free_port();
    smix(
        m,
        &["run", "--platform", "android", "--runner-port", &port, flow],
    )
    .current_dir(dir)
    .env_remove("SMIX_DEVICE")
    .env_remove("SMIX_RUNNER_PORT")
    .output()
    .unwrap()
}

#[test]
fn a_flow_file_smix_cannot_run_is_one_code_from_check_and_from_run() {
    let m = machine("exit-flow");
    let dir = machine("exit-flow-files");
    let invalid = [
        (
            "yaml.yaml",
            "appId: jp.example.app\n---\n- tapOn: [unclosed\n",
        ),
        (
            "key.yaml",
            "appId: jp.example.app\nname: login\n---\n- tapOn: go\n",
        ),
        (
            "value.yaml",
            "appId: jp.example.app\n---\n- launchApp: { clearState: \"yes\" }\n",
        ),
        (
            "direction.yaml",
            "appId: jp.example.app\n---\n- swipe: { direction: sideways }\n",
        ),
        (
            "verb.yaml",
            "appId: jp.example.app\n---\n- noSuchVerb: go\n",
        ),
    ];
    let mut judged = 0;
    for (name, body) in invalid {
        std::fs::write(dir.join(name), body).unwrap();
        for o in [check(&m, &dir, name), run_flow(&m, &dir, name)] {
            assert_eq!(code(&o), FLOW_INVALID, "{name}: {}", text(&o));
            judged += 1;
        }
    }
    assert_eq!(judged, 10);

    // a cycle is found by following runFlow, which only a run does
    for (name, next) in [("a.yaml", "b.yaml"), ("b.yaml", "a.yaml")] {
        let body = format!("appId: jp.example.app\n---\n- runFlow: {next}\n");
        std::fs::write(dir.join(name), body).unwrap();
    }
    let o = run_flow(&m, &dir, "a.yaml");
    assert_eq!(code(&o), FLOW_INVALID, "{}", text(&o));
    assert!(text(&o).contains("cycle"), "{}", text(&o));

    std::fs::write(
        dir.join("ok.yaml"),
        "appId: jp.example.app\n---\n- tapOn: go\n",
    )
    .unwrap();
    let o = check(&m, &dir, "ok.yaml");
    assert_eq!(code(&o), OK, "{}", text(&o));
    for d in [&m, &dir] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn a_flow_file_that_cannot_be_read_is_a_failure_and_not_an_invalid_flow() {
    let m = machine("exit-missing");
    let dir = machine("exit-missing-files");
    for o in [
        check(&m, &dir, "not-there.yaml"),
        run_flow(&m, &dir, "not-there.yaml"),
    ] {
        assert_eq!(code(&o), FAILED, "{}", text(&o));
    }
    // a flow that reads, with a subflow that is not there
    let body = "appId: jp.example.app\n---\n- runFlow: not-there.yaml\n";
    std::fs::write(dir.join("outer.yaml"), body).unwrap();
    let o = run_flow(&m, &dir, "outer.yaml");
    assert_eq!(code(&o), FAILED, "{}", text(&o));
    for d in [&m, &dir] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn a_flow_that_reads_with_no_runner_to_run_it_says_so() {
    let m = machine("exit-norunner");
    let dir = machine("exit-norunner-files");
    std::fs::write(
        dir.join("ok.yaml"),
        "appId: jp.example.app\n---\n- tapOn: go\n",
    )
    .unwrap();
    let o = run_flow(&m, &dir, "ok.yaml");
    assert_eq!(code(&o), NO_RUNNER, "{}", text(&o));
    for d in [&m, &dir] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn a_command_line_that_is_refused_is_a_usage_error() {
    let m = machine("exit-usage");
    let asked: [&[&str]; 4] = [
        &["lease", "acquire", "--scope", "s"],
        &["run", "--no-such-flag", "flow.yaml"],
        &[
            "lease",
            "acquire",
            "--scope",
            "s",
            "--holder",
            "a",
            "--until",
            "+99999999999999h",
        ],
        &["--owner", "not a name", "status"],
    ];
    let mut refused = 0;
    for args in asked {
        let o = run(&m, args);
        assert_eq!(code(&o), USAGE, "{args:?}: {}", text(&o));
        refused += 1;
    }
    assert_eq!(refused, 4);
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn no_source_still_has_a_code_of_its_own_for_held_or_refused() {
    let consts = u8_consts();
    assert_eq!(held(), 7, "the code scripts stop a batch on");
    let retired: Vec<_> = consts
        .iter()
        .filter(|(_, _, v)| [WAS_BUSY, STEP_FAILED].contains(v))
        .collect();
    assert!(retired.is_empty(), "{retired:?}");

    let files = super::source_tree::files(&src(), "rs");
    assert!(files.len() > 100, "{} source files read", files.len());
    let literal: Vec<_> = files
        .iter()
        .filter(|(_, body)| {
            [format!("from({WAS_BUSY})"), format!("Ok({WAS_BUSY})")]
                .iter()
                .any(|site| body.contains(site))
        })
        .map(|(path, _)| path.display().to_string())
        .collect();
    assert!(literal.is_empty(), "{literal:?}");

    // the refusals take the declared code, they do not write its number
    let root = src();
    let mut sharing: Vec<_> = files
        .iter()
        .filter(|(path, body)| !path.ends_with("device_in_use.rs") && body.contains("EXIT_CODE"))
        .map(|(path, _)| path.strip_prefix(&root).unwrap().display().to_string())
        .collect();
    sharing.sort();
    // `error.rs`, where an error is given its exit code, was `main.rs`
    // until the match that does it moved beside the error type
    assert_eq!(
        sharing,
        [
            "error.rs",
            "fence/mod.rs",
            "lease_cmd.rs",
            "scope_lease.rs",
            "scope_lease/declare.rs"
        ]
    );
}
