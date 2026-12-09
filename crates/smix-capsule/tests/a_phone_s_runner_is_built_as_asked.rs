//! The `xcodebuild` a bring-up on a phone starts is given the team and
//! the bundle id prefix it was asked for, and a refused install is said
//! from what the build wrote.
//!
//! Each case runs the real bring-up in a process of its own, under a
//! disposable machine directory, with stand-ins on `PATH` for the port
//! forwarder and for `xcodebuild`, which writes down what it was given.
//! No device is asked anything.
#![cfg(unix)]

mod standins;

use smix_capsule::runner::{
    BringUpForwardingThrough, RunnerTarget, UpOptions, machine_leases, up_on_with,
};
use smix_lease::store::LeaseDir;
use standins::{CASE, Started, WAITS, bring_up_in, executable, forwards, gone_within, pids_in};
use std::path::Path;
use std::time::Duration;

const PHONE: &str = "00008999-000A11C0FFEE003E";
const TEAM: &str = "ZZTEAM0002";
const PREFIX: &str = "SMIX_TEST_BUNDLE_PREFIX";

/// What the device is known to say when it refuses the install.
const REFUSED_INSTALL: &str = include_str!("data/a-refused-install.txt");

/// Writes its arguments one to a line beside itself, says what the file
/// beside it holds, and fails as a build does. It takes a moment to fail:
/// long enough to be recorded first.
const RECORDS_AND_FAILS: &str =
    "printf '%s\\n' \"$@\" > \"$0.argv\"\ncat \"$0.says\"\nsleep 2\nexit 65";

/// The bring-up itself, in the process `bring_up_in` started.
fn the_bring_up() {
    let root = std::env::current_dir().expect("cwd");
    // stands where the forwarder's listener would be
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            drop(stream);
        }
    });
    let prefix = std::env::var(PREFIX).ok();
    let result = up_on_with(
        &mut BringUpForwardingThrough(&root.join("forwarder")),
        &machine_leases().expect("a machine directory"),
        &root,
        PHONE,
        port,
        Some("dev.fixture"),
        Some(&root.join("Runner.xcodeproj")),
        UpOptions::default(),
        RunnerTarget::Physical {
            team: TEAM,
            bundle_prefix: prefix.as_deref(),
        },
    );
    match result {
        Ok(()) => println!("bring-up ended: up"),
        Err(why) => println!("bring-up error: {why}"),
    }
}

fn a_phone_checkout() -> (tempfile::TempDir, Started) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::create_dir(root.join("Runner.xcodeproj")).expect("a project to name");
    executable(&root.join("forwarder"), WAITS);
    executable(&root.join("xcodebuild"), RECORDS_AND_FAILS);
    std::fs::write(root.join("xcodebuild.says"), REFUSED_INSTALL).expect("what the build says");
    let started = Started {
        pid_files: vec![root.join("forwarder.pids")],
        children: Vec::new(),
    };
    (dir, started)
}

/// What the stand-in `xcodebuild` was started with, one argument each.
fn argv_given(root: &Path, said: &str) -> Vec<String> {
    std::fs::read_to_string(root.join("xcodebuild.argv"))
        .unwrap_or_else(|e| panic!("xcodebuild was never started ({e}):\n{said}"))
        .lines()
        .map(str::to_string)
        .collect()
}

fn count(argv: &[String], matches: impl Fn(&str) -> bool) -> usize {
    argv.iter().filter(|a| matches(a)).count()
}

fn signed_for_the_phone(argv: &[String]) {
    for exactly_once in [
        format!("DEVELOPMENT_TEAM={TEAM}"),
        "CODE_SIGN_STYLE=Automatic".to_string(),
        "-allowProvisioningUpdates".to_string(),
        format!("platform=iOS,id={PHONE}"),
    ] {
        assert_eq!(
            count(argv, |a| a == exactly_once),
            1,
            "{exactly_once} is not given exactly once: {argv:#?}"
        );
    }
    let destination = argv.iter().position(|a| a == "-destination");
    assert_eq!(
        destination.and_then(|at| argv.get(at + 1)),
        Some(&format!("platform=iOS,id={PHONE}")),
        "the phone is not the destination: {argv:#?}"
    );
    assert_eq!(
        count(argv, |a| a.starts_with("PRODUCT_BUNDLE_IDENTIFIER=")),
        0,
        "one id for every target would give the app and the test bundle the same one: {argv:#?}"
    );
}

#[test]
fn a_prefix_reaches_xcodebuild_once_and_a_refused_install_is_said_first() {
    if std::env::var(CASE).is_ok() {
        return the_bring_up();
    }
    let (dir, _started) = a_phone_checkout();
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_prefix_reaches_xcodebuild_once_and_a_refused_install_is_said_first",
        "phone",
        &[(PREFIX, "com.example.team")],
    );

    let argv = argv_given(root, &said);
    signed_for_the_phone(&argv);
    assert_eq!(
        count(&argv, |a| a.starts_with("SMIX_RUNNER_BUNDLE_PREFIX=")),
        1,
        "{argv:#?}"
    );
    assert_eq!(
        count(&argv, |a| a == "SMIX_RUNNER_BUNDLE_PREFIX=com.example.team"),
        1,
        "{argv:#?}"
    );

    let leads = format!(
        "bring-up error: xcodebuild exited early (exit status: 65) — {PHONE} already has a \
         runner signed by team ZZTEAM0001"
    );
    assert!(
        said.contains(&leads),
        "the failure does not lead with the refused install:\n{said}"
    );
    for part in [
        format!("this build is signed by team {TEAM}"),
        "add `--runner-bundle-prefix <PREFIX>` to `smix runner up`".to_string(),
        format!("smix sim uninstall --device {PHONE} --app dev.smix.SmixRunnerUITests.xctrunner"),
    ] {
        assert!(said.contains(&part), "{part:?} is missing:\n{said}");
    }

    let forwarders = pids_in(&root.join("forwarder.pids"));
    assert_eq!(
        forwarders.len(),
        1,
        "one bring-up starts one forwarder:\n{said}"
    );
    assert!(
        gone_within(forwarders[0], Duration::from_secs(10)),
        "the forwarder (pid {}) outlived the build that failed:\n{said}",
        forwarders[0]
    );
    let rows = forwards(&LeaseDir::at(root.join("leases")), PHONE);
    assert!(
        rows.is_empty(),
        "a port forward is still recorded: {rows:?}\n{said}"
    );
}

#[test]
fn a_build_with_no_prefix_is_given_none() {
    if std::env::var(CASE).is_ok() {
        return the_bring_up();
    }
    let (dir, _started) = a_phone_checkout();
    let said = bring_up_in(
        dir.path(),
        "a_build_with_no_prefix_is_given_none",
        "phone",
        &[],
    );
    let argv = argv_given(dir.path(), &said);
    signed_for_the_phone(&argv);
    assert_eq!(
        count(&argv, |a| a.contains("SMIX_RUNNER_BUNDLE_PREFIX")),
        0,
        "a prefix nobody asked for was given: {argv:#?}"
    );
}
