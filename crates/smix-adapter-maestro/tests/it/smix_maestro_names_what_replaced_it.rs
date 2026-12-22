//! `smix-maestro` runs nothing since 27: every use of it exits 2 and names
//! the `smix run` spelling of each option and variable it was given.

use std::process::{Command, Output};

fn smix_maestro(args: &[&str], variables: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_smix-maestro"))
        // it asks no device; these hold that for a binary that would
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env("ANDROID_HOME", std::env::temp_dir().join("no-sdk-here"))
        .env_remove("SMIX_UDID")
        .env_remove("SMIX_BUNDLE_ID")
        .envs(variables.iter().copied())
        .args(args)
        .output()
        .expect("run smix-maestro")
}

fn refused(args: &[&str], variables: &[(&str, &str)]) -> Vec<String> {
    let out = smix_maestro(args, variables);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(2), "{args:?}: {said}");
    assert!(out.stdout.is_empty(), "{args:?} printed on stdout");
    said.lines().map(str::to_string).collect()
}

const COMMAND: &str = "error: smix-maestro test <FLOW> is gone in smix 27; use smix run <FLOW>, \
                       smix-maestro was the legacy alias of smix run";

#[test]
fn every_use_names_smix_run() {
    let mut walked = 0;
    for args in [
        &["test", "flow.yaml"][..],
        &["test"],
        &[],
        &["--help"],
        &["test", "--no-such-flag"],
    ] {
        assert_eq!(refused(args, &[]), [COMMAND], "{args:?}");
        walked += 1;
    }
    assert_eq!(walked, 5);
}

#[test]
fn each_option_names_the_one_smix_run_takes() {
    let mut walked = 0;
    for (old, now) in [
        ("--udid", "--device"),
        ("--bundle-id", "--app"),
        ("--runner-port", "--runner-port"),
        ("--no-launch", "--no-launch"),
        ("--platform", "--platform"),
        ("--apps-config", "--apps-config"),
    ] {
        let line = format!(
            "error: smix-maestro test {old} is gone in smix 27; use smix run {now}, \
             smix run takes every flag this did"
        );
        let apart = refused(&["test", old, "x", "flow.yaml"], &[]);
        assert_eq!(apart, [COMMAND, &line], "{old}");
        let joined = refused(&["test", &format!("{old}=x"), "flow.yaml"], &[]);
        assert_eq!(joined, [COMMAND, &line], "{old}=x");
        walked += 1;
    }
    assert_eq!(walked, 6);
}

#[test]
fn a_variable_smix_run_does_not_read_is_named() {
    let set = [
        ("SMIX_UDID", "d"),
        ("SMIX_BUNDLE_ID", "a"),
        ("SMIX_PLATFORM", "ios"),
    ];
    assert_eq!(
        refused(&["test", "flow.yaml"], &set),
        [
            COMMAND,
            "error: SMIX_UDID for smix-maestro is gone in smix 27; use SMIX_DEVICE, \
             smix run does not read SMIX_UDID",
            "error: SMIX_BUNDLE_ID for smix-maestro is gone in smix 27; use smix run --app, \
             smix run does not read SMIX_BUNDLE_ID",
        ]
    );
}
