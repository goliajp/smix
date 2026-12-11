//! A `runner up` on Android that fails says whose failure it is.
//!
//! The bring-up used to end in a sentence only, and every failure of it
//! printed `cause: "unknown"`. Each row here is one place a sentence of it
//! is first built, driven through the real binary with a stand-in `adb`
//! (and `gradlew` where the row needs one), a machine directory of its own
//! and a made-up emulator nothing else takes. The rows of what happens
//! after the instrumentation is started are in the `_started` file, those
//! of an emulator that is not this command's to drive in `_held`; every
//! place, driven or not, is listed in the `_origins` file.
#![cfg(unix)]

use std::process::Output;

use super::a_device_change_is_read_back::{Host, listed};
pub(super) use super::a_failed_android_runner_up_sentences::{
    APK, a_current_apk, an_apk_older_than_its_sources,
};
use super::a_failed_android_runner_up_sentences::{Row, Said, driven, not_listed};
use super::a_runner_failure_says_whose_it_is::{host, leases, registered, smix_on};
use super::every_command_answers_in_json::{EMULATOR, executable};
use smix_simctl::registry::DeviceKind;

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

/// `runner up` on a port nobody answers on: what it printed, and the port.
fn up(host: &Host) -> (Output, String) {
    let port = super::nobody_listens::nobody_listens();
    (up_with(host, &port, &[]), port.to_string())
}

/// The temporary directory of `host` as smix names it once resolved.
fn resolved(host: &Host) -> String {
    let dir = host
        .dir
        .path()
        .canonicalize()
        .expect("the temp dir resolves");
    dir.display().to_string()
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

fn adb_does_not_start() -> Said {
    use std::os::unix::fs::PermissionsExt;
    let host = claimed("up-no-adb", "");
    let adb = host.dir.path().join("sdk/platform-tools/adb");
    std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o644)).expect("chmod");
    let says = format!(
        "adb at {} (from $ANDROID_HOME) could not be started: Permission denied (os error 13)",
        adb.display()
    );
    Said {
        out: up(&host).0,
        says,
    }
}

fn an_emulator_nobody_registered_is_not_listed() -> Said {
    let out = up(&host("up-not-listed")).0;
    Said {
        out,
        says: not_listed(),
    }
}

fn a_registered_emulator_is_not_listed() -> Said {
    let host = host("up-registered-not-listed");
    registered(
        &host,
        "emu-a",
        EMULATOR,
        DeviceKind::Emulator,
        Some("emu_a"),
    );
    Said {
        out: up(&host).0,
        says: not_listed(),
    }
}

fn gradle_is_not_there() -> Said {
    let host = claimed("up-no-gradlew", "");
    an_apk_older_than_its_sources(&host, None);
    let says = format!(
        "the Android runner needs a build and ./gradlew could not start: No such file or \
         directory (os error 2)\nIts project is at {}/android-runner — an Android SDK is \
         required, the same way the iOS runner requires Xcode.",
        resolved(&host)
    );
    Said {
        out: up(&host).0,
        says,
    }
}

fn gradle_fails() -> Said {
    let host = claimed("up-gradle-fails", "");
    an_apk_older_than_its_sources(&host, Some("echo 'BUILD FAILED in 1s'; exit 1"));
    let says = format!(
        "building the Android runner failed in {}/android-runner:\nBUILD FAILED in 1s\n",
        resolved(&host)
    );
    Said {
        out: up(&host).0,
        says,
    }
}

fn gradle_builds_no_apk() -> Said {
    let host = claimed("up-gradle-no-apk", "");
    let apk = an_apk_older_than_its_sources(&host, None);
    let gradlew = host.dir.path().join("android-runner/gradlew");
    executable(
        &gradlew,
        &format!("#!/bin/sh\nrm -f '{}'\nexit 0\n", apk.display()),
    );
    let says = format!(
        "the gradle build reported success but produced no APK at {}/{APK}",
        resolved(&host)
    );
    Said {
        out: up(&host).0,
        says,
    }
}

fn no_android_sdk() -> Said {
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
    let out = smix_on(&host, &line)
        .env_remove("ANDROID_HOME")
        .output()
        .expect("smix runs");
    let default = if cfg!(target_os = "macos") {
        "Library/Android/sdk"
    } else {
        "Android/Sdk"
    };
    let says = format!(
        "the Android runner is built on this machine and needs the Android SDK, which is not \
         in any place smix looks: {}/{default} (from the SDK's default location). Set \
         ANDROID_HOME to the SDK.",
        host.machine.display()
    );
    Said { out, says }
}

fn adb_refuses_the_install() -> Said {
    let host = claimed(
        "up-install-refused",
        "*\\ install\\ *) echo 'Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]' >&2; exit 1;;",
    );
    a_current_apk(&host);
    let says = "adb install failed: Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]".to_string();
    Said {
        out: up(&host).0,
        says,
    }
}

fn adb_refuses_the_forward() -> Said {
    let host = claimed(
        "up-forward-refused",
        "*forward\\ tcp*) echo 'error: cannot bind listener' >&2; exit 1;;",
    );
    a_current_apk(&host);
    let (out, port) = up(&host);
    let says = format!(
        "adb forward tcp:{port} tcp:28080 failed: error: cannot bind listener\nNothing was \
         started on {EMULATOR}. The runner's package this command installed stays there."
    );
    Said { out, says }
}

const ROWS: [Row; 9] = [
    Row {
        origin: "smix-adb binary.rs:check_starts",
        fails: "the adb of this machine cannot be started",
        cause: "host",
        drive: adb_does_not_start,
    },
    Row {
        origin: "smix-capsule runner_android/up.rs:up_with_options (not listed, unregistered)",
        fails: "the emulator the caller named is registered nowhere and adb does not list it",
        cause: "flow",
        drive: an_emulator_nobody_registered_is_not_listed,
    },
    Row {
        origin: "smix-capsule runner_android/up.rs:up_with_options (not listed, registered)",
        fails: "a registered emulator that adb does not list as ready",
        cause: "device",
        drive: a_registered_emulator_is_not_listed,
    },
    Row {
        origin: "smix-capsule runner_android/apk.rs:build_apk_in (not started)",
        fails: "./gradlew of the checkout's runner tree cannot be started",
        cause: "host",
        drive: gradle_is_not_there,
    },
    Row {
        origin: "smix-capsule runner_android/apk.rs:build_apk_in (failed)",
        fails: "gradle ends the build in failure, in its own words",
        cause: "unknown",
        drive: gradle_fails,
    },
    Row {
        origin: "smix-capsule runner_android/apk.rs:build_apk_in (no APK)",
        fails: "gradle says the build succeeded and wrote no APK",
        cause: "host",
        drive: gradle_builds_no_apk,
    },
    Row {
        origin: "smix-capsule runner_android/apk.rs:no_sdk",
        fails: "the runner has to be built and this machine has no Android SDK",
        cause: "host",
        drive: no_android_sdk,
    },
    Row {
        origin: "smix-adb packages.rs:install_test_apk (adb exited)",
        fails: "adb ends `adb install` in failure, in its own words",
        cause: "unknown",
        drive: adb_refuses_the_install,
    },
    Row {
        origin: "smix-adb forwarding.rs:install (adb exited)",
        fails: "adb ends `adb forward` in failure, in its own words",
        cause: "unknown",
        drive: adb_refuses_the_forward,
    },
];

#[test]
fn a_failed_android_runner_up_says_whose_failure_it_is_before_it_starts_anything() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 9);
}

/// The place and cause of each row, for the list of every place.
pub(super) fn origins() -> Vec<(&'static str, &'static str)> {
    ROWS.iter().map(|r| (r.origin, r.cause)).collect()
}
