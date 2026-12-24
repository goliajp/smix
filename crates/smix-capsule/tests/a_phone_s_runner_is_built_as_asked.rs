//! The `xcodebuild` a bring-up on a phone starts is given the team and
//! the bundle id prefix it was asked for, and a refused install or a
//! phone that would not turn on automation mode is said from what the
//! build wrote.
//!
//! Each case runs the real bring-up in a process of its own, under a
//! disposable machine directory, with stand-ins on `PATH` for the port
//! forwarder, for `xcodebuild`, which writes down what it was given, and
//! for `xcrun`, which writes down every call and lists the one made-up
//! simulator. No device is asked anything.
#![cfg(unix)]

mod standins;

use smix_capsule::runner::{
    BringUpForwardingThrough, RunnerTarget, UpOptions, build_record, machine_leases, up_on_with,
};
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use standins::{
    CASE, RECORDS_AND_LISTS, Started, WAITS, a_port_answering_now, a_port_answering_once,
    bring_up_in, ended, executable, forwards, gone_within, listing, pids_in, rows, xcrun_calls,
    xcrun_never_asked,
};
use std::path::Path;
use std::time::Duration;

const PHONE: &str = "00008999-000A11C0FFEE003E";
const TEAM: &str = "ZZTEAM0002";
const SIMULATOR: &str = "0F0F0F0F-1111-2222-3333-5555AAAA0C11";
const PREFIX: &str = "SMIX_TEST_BUNDLE_PREFIX";

/// What the device is known to say when it refuses the install.
const REFUSED_INSTALL: &str = include_str!("data/a-refused-install.txt");

/// What a phone's test runner is known to say when it gave up turning on
/// automation mode.
const AUTOMATION_MODE: &str = include_str!("data/automation-mode-timed-out.txt");

/// Writes its arguments one to a line beside itself, says what the file
/// beside it holds, and fails as a build does. It takes a moment to fail:
/// long enough to be recorded first.
const RECORDS_AND_FAILS: &str =
    "printf '%s\\n' \"$@\" > \"$0.argv\"\ncat \"$0.says\"\nsleep 2\nexit 65";

/// The bring-up itself, in the process `bring_up_in` started.
fn the_bring_up() {
    let root = std::env::current_dir().expect("cwd");
    let port = match std::env::var(CASE).as_deref() {
        Ok("held") => a_port_answering_now(true),
        _ => a_port_answering_once(root.join("forwarder.pids")),
    };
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
        Ok(_) => println!("bring-up ended: up"),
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
    executable(&root.join("xcrun"), RECORDS_AND_LISTS);
    std::fs::write(root.join("xcrun.lists"), listing(SIMULATOR)).expect("what the listing says");
    let phone = serde_json::json!({"deviceName": "x", "kind": "physicalIos",
        "udid": PHONE, "runtime": "", "deviceType": ""});
    let phone = serde_json::from_value(phone).expect("a registry row");
    smix_simctl::registry::SimRegistry::register(&root.join("devices"), "made-up", phone)
        .expect("registered in the test's machine directory");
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
    xcrun_never_asked(root, &said);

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
    assert_eq!(
        build_record::read(&LeaseDir::at(root.join("leases")), PHONE),
        Ok(None),
        "how the runner was signed is still recorded after the bring-up that failed:\n{said}"
    );
}

/// The phone's test runner gave up turning on automation mode: the
/// failure says the switch is the likely reason, and keeps the line.
#[test]
fn a_phone_that_would_not_turn_on_automation_mode_names_the_switch_as_likely() {
    if std::env::var(CASE).is_ok() {
        return the_bring_up();
    }
    let (dir, _started) = a_phone_checkout();
    let root = dir.path();
    std::fs::write(root.join("xcodebuild.says"), AUTOMATION_MODE).expect("what the build says");
    let said = bring_up_in(
        root,
        "a_phone_that_would_not_turn_on_automation_mode_names_the_switch_as_likely",
        "phone",
        &[],
    );
    xcrun_never_asked(root, &said);
    let leads = format!(
        "bring-up error: likely: UI Automation is off on {PHONE} (Settings → Developer → \
         Enable UI Automation)."
    );
    assert!(said.contains(&leads), "{said}");
    assert!(
        said.contains(
            "xcodebuild said: The test runner failed to initialize for UI testing. \
             (Underlying Error: Timed out while enabling automation mode.)"
        ),
        "the line xcodebuild wrote is not kept:\n{said}"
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
    xcrun_never_asked(dir.path(), &said);
    let argv = argv_given(dir.path(), &said);
    signed_for_the_phone(&argv);
    assert_eq!(
        count(&argv, |a| a.contains("SMIX_RUNNER_BUNDLE_PREFIX")),
        0,
        "a prefix nobody asked for was given: {argv:#?}"
    );
}

/// The wait for "the port answers" was satisfied by whoever held the
/// port first: the forwarder could not bind it, and the build went on
/// through a listener no ledger records.
#[test]
fn a_port_somebody_already_holds_stops_the_bring_up_before_a_forwarder_is_started() {
    if std::env::var(CASE).is_ok() {
        return the_bring_up();
    }
    let (dir, _started) = a_phone_checkout();
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_port_somebody_already_holds_stops_the_bring_up_before_a_forwarder_is_started",
        "held",
        &[],
    );
    xcrun_never_asked(root, &said);
    assert!(
        said.contains("bring-up error: port ") && said.contains(" already takes connections"),
        "the bring-up did not refuse by naming the port that is held:\n{said}"
    );
    assert_eq!(
        pids_in(&root.join("forwarder.pids")),
        Vec::<u32>::new(),
        "a forwarder was started on a port it could not bind:\n{said}"
    );
    assert!(
        !root.join("xcodebuild.argv").exists(),
        "the build was started through a listener that is not the forwarder:\n{said}"
    );
    let rows = forwards(&LeaseDir::at(root.join("leases")), PHONE);
    assert!(rows.is_empty(), "{rows:?}\n{said}");
}

/// A hard cycle, in the process `bring_up_in` started: the ledger the
/// case names is written first, around a runner that is gone.
fn the_cycle(case: &str) {
    let root = std::env::current_dir().expect("cwd");
    let leases = machine_leases().expect("a machine directory");
    let (device, port) = match case {
        "simulator" => (SIMULATOR, a_port_answering_now(false)),
        _ => (PHONE, a_port_answering_once(root.join("forwarder.pids"))),
    };
    let add = |row| smix_lease::store::add_resource(&leases, device, row).expect("record a row");
    smix_lease::store::record_claim(&leases, device, "a made-up device behind stand-ins")
        .expect("claim it");
    add(Resource::Runner {
        port,
        proc: ended(),
        bundle: Some("dev.fixture".into()),
        log: None,
    });
    if case != "simulator" {
        add(Resource::PortForward {
            local_port: port,
            device_port: port,
            proc: ended(),
        });
    }
    if case == "built" {
        let signed = build_record::Signed {
            team: TEAM.into(),
            bundle_prefix: Some("com.example.team".into()),
        };
        build_record::write(&leases, device, Some(&signed)).expect("record the build");
    }
    let result = smix_capsule::runner::cycle_with(
        &mut BringUpForwardingThrough(&root.join("forwarder")),
        &leases,
        &root,
        port,
        Some(&root.join("Runner.xcodeproj")),
    );
    match result {
        Ok(()) => println!("cycle ended: up"),
        Err(why) => println!("cycle error: {why}"),
    }
}

/// A hard cycle built the runner for a simulator destination with the
/// phone's id, signed by nobody.
#[test]
fn a_hard_cycle_on_a_phone_builds_the_runner_as_it_was_recorded_built() {
    if let Ok(case) = std::env::var(CASE) {
        return the_cycle(&case);
    }
    let (dir, _started) = a_phone_checkout();
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_hard_cycle_on_a_phone_builds_the_runner_as_it_was_recorded_built",
        "built",
        &[],
    );
    xcrun_never_asked(root, &said);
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
        "the rebuild is not under the prefix the runner was built under: {argv:#?}"
    );
}

#[test]
fn a_hard_cycle_on_a_phone_with_no_record_of_how_it_was_built_is_refused_by_name() {
    if let Ok(case) = std::env::var(CASE) {
        return the_cycle(&case);
    }
    let (dir, _started) = a_phone_checkout();
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_hard_cycle_on_a_phone_with_no_record_of_how_it_was_built_is_refused_by_name",
        "unsaid",
        &[],
    );
    xcrun_never_asked(root, &said);
    assert!(
        !root.join("xcodebuild.argv").exists(),
        "a build was started for a phone nobody said how to sign:\n{said}"
    );
    for part in [
        "cycle error: the runner on ".to_string(),
        "does not say which team signed it".to_string(),
        format!("smix runner down --device {PHONE}"),
        format!("smix runner up --device {PHONE} --app <bundle-id> --team <TEAM>"),
    ] {
        assert!(said.contains(&part), "{part:?} is missing:\n{said}");
    }
    assert_eq!(
        rows(root, PHONE, |r| matches!(r, Resource::Runner { .. })),
        1,
        "the runner's row went with a refusal:\n{said}"
    );
    assert_eq!(
        rows(root, PHONE, |r| matches!(r, Resource::PortForward { .. })),
        1,
        "the forward's row went with a refusal:\n{said}"
    );
}

#[test]
fn a_hard_cycle_on_a_simulator_is_built_unsigned_for_its_id() {
    if let Ok(case) = std::env::var(CASE) {
        return the_cycle(&case);
    }
    let (dir, _started) = a_phone_checkout();
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_hard_cycle_on_a_simulator_is_built_unsigned_for_its_id",
        "simulator",
        &[],
    );
    let argv = argv_given(root, &said);
    let destination = argv.iter().position(|a| a == "-destination");
    assert_eq!(
        destination.and_then(|at| argv.get(at + 1)),
        Some(&format!("id={SIMULATOR}")),
        "{argv:#?}"
    );
    let scheme = argv.iter().position(|a| a == "-scheme");
    assert_eq!(
        scheme.and_then(|at| argv.get(at + 1)).map(String::as_str),
        Some("SmixRunnerWatch"),
        "the scheme is not the one the listing's watch runtime picks: {argv:#?}"
    );
    let calls = xcrun_calls(root);
    assert_eq!(
        calls,
        ["simctl list devices -j"],
        "simctl was not asked for the device listing exactly once:\n{said}"
    );
    assert_eq!(
        count(&argv, |a| a.starts_with("DEVELOPMENT_TEAM=")
            || a.starts_with("SMIX_RUNNER_BUNDLE_PREFIX=")),
        0,
        "a simulator's runner was signed: {argv:#?}"
    );
    assert_eq!(
        pids_in(&root.join("forwarder.pids")),
        Vec::<u32>::new(),
        "a port forwarder was started for a simulator:\n{said}"
    );
}
