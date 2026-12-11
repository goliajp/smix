//! A `runner up` on Android that fails says whose failure it is.
//!
//! The bring-up used to end in a sentence only, and every failure of it
//! printed `cause: "unknown"`. Each row here is one place a sentence of it
//! is first built, driven through the real binary with a stand-in `adb`
//! (and `gradlew` where the row needs one), a machine directory of its own
//! and a made-up emulator nothing else takes. The rows of what happens
//! after the instrumentation is started are in the `_started` file; every
//! place, driven or not, is listed in the `_origins` file.
#![cfg(unix)]

use std::path::PathBuf;
use std::process::Output;

use super::a_device_change_is_read_back::{Host, listed};
use super::a_json_answer_is_one_object::object;
use super::a_runner_failure_says_whose_it_is::{Row, host, leases, registered, smix_on};
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::{EMULATOR, executable};
use smix_simctl::registry::DeviceKind;

const APK: &str =
    "android-runner/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk";

/// `runner up` on the made-up emulator, on a port nobody answers on, with
/// `env` set for the command.
pub(super) fn up_with(host: &Host, port: &str, env: &[(&str, &str)]) -> Output {
    let line = [
        "runner",
        "up",
        "--platform",
        "android",
        "--device",
        EMULATOR,
        "--runner-port",
        port,
        "--json",
    ];
    let mut command = smix_on(host, &line);
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("smix runs")
}

fn up(host: &Host) -> Output {
    let port = super::nobody_listens::nobody_listens();
    up_with(host, &port, &[])
}

/// A machine whose adb lists the emulator, which this machine claimed, and
/// whose adb answers as `arms` say before anything else.
pub(super) fn claimed(tag: &str, arms: &str) -> Host {
    let host = host(tag);
    host.adb(&format!("{arms}\n{}\n*pidof*) exit 1;;", listed()));
    smix_lease::store::record_claim(&leases(&host), EMULATOR, "a made-up emulator")
        .expect("claim it");
    host
}

/// An APK in the checkout's runner tree no older than its sources.
pub(super) fn a_current_apk(host: &Host) -> PathBuf {
    let apk = host.dir.path().join(APK);
    std::fs::create_dir_all(apk.parent().expect("a directory")).expect("the APK's directory");
    std::fs::write(&apk, "an apk").expect("an APK");
    apk
}

/// An APK an hour older than the Kotlin beside it, so gradle is run, with
/// a `gradlew` that runs `script` when one is given.
pub(super) fn an_apk_older_than_its_sources(host: &Host, gradlew: Option<&str>) -> PathBuf {
    let apk = a_current_apk(host);
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&apk)
        .and_then(|f| f.set_modified(hour_ago))
        .expect("age the APK");
    let tree = host.dir.path().join("android-runner");
    let src = tree.join("app/src/androidTest");
    std::fs::create_dir_all(&src).expect("the sources' directory");
    std::fs::write(src.join("RunnerTest.kt"), "class RunnerTest").expect("a source");
    if let Some(script) = gradlew {
        executable(&tree.join("gradlew"), &format!("#!/bin/sh\n{script}\n"));
    }
    apk
}

/// Drive every row: exit 1, one JSON object that is not ok, the row's
/// cause, and the sentence in `why` the same as on stderr. The count of
/// rows driven.
pub(super) fn driven(rows: &[Row]) -> usize {
    let mut driven = 0;
    let mut wrong = Vec::new();
    for row in rows {
        let out = (row.drive)();
        let what = row.origin;
        assert_eq!(out.status.code(), Some(1), "{what}: {}", text(&out));
        let said = object(&out, what);
        assert_eq!(said["ok"], false, "{what}: {said}");
        assert_eq!(said["verb"], "runner up", "{what}: {said}");
        let why = said["why"].as_str().expect("a sentence");
        assert!(why.contains(row.says), "{what}: {said}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(&format!("error: {why}")),
            "{what}: the reason is not the sentence on stderr: {stderr}"
        );
        if said["cause"] != row.cause {
            wrong.push(format!(
                "{what} ({}) is the {}'s and printed {}",
                row.fails, row.cause, said["cause"]
            ));
        }
        driven += 1;
    }
    assert_eq!(wrong, Vec::<String>::new(), "{}", wrong.join("\n"));
    driven
}

fn adb_does_not_start() -> Output {
    use std::os::unix::fs::PermissionsExt;
    let host = claimed("up-no-adb", "");
    let adb = host.dir.path().join("sdk/platform-tools/adb");
    std::fs::set_permissions(adb, std::fs::Permissions::from_mode(0o644)).expect("chmod");
    up(&host)
}

fn an_emulator_nobody_registered_is_not_listed() -> Output {
    up(&host("up-not-listed"))
}

fn a_registered_emulator_is_not_listed() -> Output {
    let host = host("up-registered-not-listed");
    registered(
        &host,
        "emu-a",
        EMULATOR,
        DeviceKind::Emulator,
        Some("emu_a"),
    );
    up(&host)
}

fn an_emulator_nobody_claimed() -> Output {
    let host = host("up-unclaimed");
    host.adb(&listed());
    up(&host)
}

fn an_emulator_whose_ledger_does_not_read() -> Output {
    let host = host("up-ledger-unread");
    host.adb(&listed());
    let ledger = leases(&host).path().join(format!("{EMULATOR}.json"));
    std::fs::create_dir_all(ledger.parent().expect("a directory")).expect("the ledgers' place");
    std::fs::write(ledger, "{ not a ledger").expect("write");
    up(&host)
}

fn gradle_is_not_there() -> Output {
    let host = claimed("up-no-gradlew", "");
    an_apk_older_than_its_sources(&host, None);
    up(&host)
}

fn gradle_fails() -> Output {
    let host = claimed("up-gradle-fails", "");
    an_apk_older_than_its_sources(&host, Some("echo 'BUILD FAILED in 1s'; exit 1"));
    up(&host)
}

fn gradle_builds_no_apk() -> Output {
    let host = claimed("up-gradle-no-apk", "");
    let apk = an_apk_older_than_its_sources(&host, None);
    let gradlew = host.dir.path().join("android-runner/gradlew");
    executable(
        &gradlew,
        &format!("#!/bin/sh\nrm -f '{}'\nexit 0\n", apk.display()),
    );
    up(&host)
}

fn no_android_sdk() -> Output {
    let host = claimed("up-no-sdk", "");
    let port = super::nobody_listens::nobody_listens();
    let line = [
        "runner",
        "up",
        "--platform",
        "android",
        "--device",
        EMULATOR,
        "--runner-port",
        &port,
        "--json",
    ];
    // adb from PATH, and no SDK in any place looked in
    smix_on(&host, &line)
        .env_remove("ANDROID_HOME")
        .output()
        .expect("smix runs")
}

fn adb_refuses_the_install() -> Output {
    let host = claimed(
        "up-install-refused",
        "*\\ install\\ *) echo 'Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]' >&2; exit 1;;",
    );
    a_current_apk(&host);
    up(&host)
}

fn adb_refuses_the_forward() -> Output {
    let host = claimed(
        "up-forward-refused",
        "*forward\\ tcp*) echo 'error: cannot bind listener' >&2; exit 1;;",
    );
    a_current_apk(&host);
    up(&host)
}

const ROWS: [Row; 11] = [
    Row {
        origin: "smix-adb binary.rs:check_starts",
        fails: "the adb of this machine cannot be started",
        cause: "host",
        says: "could not be started",
        drive: adb_does_not_start,
    },
    Row {
        origin: "smix-capsule runner_android/up.rs:up_with_options (not listed, unregistered)",
        fails: "the emulator the caller named is registered nowhere and adb does not list it",
        cause: "flow",
        says: "adb has no ready device \"emulator-5998\"",
        drive: an_emulator_nobody_registered_is_not_listed,
    },
    Row {
        origin: "smix-capsule runner_android/up.rs:up_with_options (not listed, registered)",
        fails: "a registered emulator that adb does not list as ready",
        cause: "device",
        says: "adb has no ready device \"emulator-5998\"",
        drive: a_registered_emulator_is_not_listed,
    },
    Row {
        origin: "smix-capsule device_fence.rs:refused (Unanswered)",
        fails: "an emulator nothing of smix booted and nobody claimed",
        cause: "flow",
        says: "was not started by smix and nobody has claimed it",
        drive: an_emulator_nobody_claimed,
    },
    Row {
        origin: "smix-capsule device_fence.rs:refused (LedgerUnread)",
        fails: "the emulator's ledger on this machine does not parse",
        cause: "host",
        says: "the device ledger could not be read",
        drive: an_emulator_whose_ledger_does_not_read,
    },
    Row {
        origin: "smix-capsule runner_android/apk.rs:build_apk_in (not started)",
        fails: "./gradlew of the checkout's runner tree cannot be started",
        cause: "host",
        says: "./gradlew could not start",
        drive: gradle_is_not_there,
    },
    Row {
        origin: "smix-capsule runner_android/apk.rs:build_apk_in (failed)",
        fails: "gradle ends the build in failure, in its own words",
        cause: "unknown",
        says: "building the Android runner failed in",
        drive: gradle_fails,
    },
    Row {
        origin: "smix-capsule runner_android/apk.rs:build_apk_in (no APK)",
        fails: "gradle says the build succeeded and wrote no APK",
        cause: "host",
        says: "the gradle build reported success but produced no APK",
        drive: gradle_builds_no_apk,
    },
    Row {
        origin: "smix-capsule runner_android/apk.rs:no_sdk",
        fails: "the runner has to be built and this machine has no Android SDK",
        cause: "host",
        says: "needs the Android SDK, which is not in any place smix looks",
        drive: no_android_sdk,
    },
    Row {
        origin: "smix-adb packages.rs:install_test_apk (adb exited)",
        fails: "adb ends `adb install` in failure, in its own words",
        cause: "unknown",
        says: "adb install failed: Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]",
        drive: adb_refuses_the_install,
    },
    Row {
        origin: "smix-adb forwarding.rs:install (adb exited)",
        fails: "adb ends `adb forward` in failure, in its own words",
        cause: "unknown",
        says: "failed: error: cannot bind listener\nNothing was started on emulator-5998",
        drive: adb_refuses_the_forward,
    },
];

#[test]
fn a_failed_android_runner_up_says_whose_failure_it_is_before_it_starts_anything() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 11);
}

/// The place and cause of each row, for the list of every place.
pub(super) fn origins() -> Vec<(&'static str, &'static str)> {
    ROWS.iter().map(|r| (r.origin, r.cause)).collect()
}
