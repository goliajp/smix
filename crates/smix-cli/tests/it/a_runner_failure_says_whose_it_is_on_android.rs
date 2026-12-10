//! The rows of `runner uninstall` and of `runner down` on Android: an adb
//! that does not start is this machine's, and what adb says when it ends
//! in failure is left unjudged, with the sentence kept.

use std::process::Output;

use super::a_device_change_is_read_back::Host;
use super::a_runner_failure_says_whose_it_is::{Row, driven, host, leases, run};

const SERIAL: &str = "emulator-5996";

fn uninstall(host: &Host) -> Output {
    run(host, &["runner", "uninstall", "--device", SERIAL, "--json"])
}

fn down(host: &Host) -> Output {
    let line = [
        "runner",
        "down",
        "--platform",
        "android",
        "--device",
        SERIAL,
    ];
    run(host, &[&line[..], &["--json"]].concat())
}

/// A machine whose adb is a file that cannot be run.
fn with_an_adb_that_does_not_start(tag: &str) -> Host {
    use std::os::unix::fs::PermissionsExt;
    let host = host(tag);
    let adb = host.dir.path().join("sdk/platform-tools/adb");
    std::fs::set_permissions(adb, std::fs::Permissions::from_mode(0o644)).expect("chmod");
    host
}

/// A machine whose adb refuses `am force-stop` in words of its own.
fn with_a_stop_adb_refuses(tag: &str) -> Host {
    let host = host(tag);
    host.adb("*force-stop*) echo 'error: device offline' >&2; exit 1;;");
    host
}

fn uninstall_with_an_adb_that_does_not_start() -> Output {
    uninstall(&with_an_adb_that_does_not_start("uninstall-no-adb"))
}

fn uninstall_where_adb_refuses_the_stop() -> Output {
    uninstall(&with_a_stop_adb_refuses("uninstall-stop-refused"))
}

fn uninstall_where_the_device_refuses_the_removal() -> Output {
    let host = host("uninstall-refused");
    host.adb(
        "*pm\\ list\\ packages*) echo 'package:dev.smix.runner.test';;\n\
         *uninstall*) echo 'Failure [DELETE_FAILED_INTERNAL_ERROR]';;",
    );
    uninstall(&host)
}

fn down_with_an_adb_that_does_not_start() -> Output {
    down(&with_an_adb_that_does_not_start("down-no-adb"))
}

fn down_where_whose_run_it_is_does_not_read() -> Output {
    let host = host("down-android-unread");
    let ledger = leases(&host).path().join(format!("{SERIAL}.json"));
    std::fs::create_dir_all(ledger.parent().expect("a directory")).expect("the ledgers' place");
    std::fs::write(ledger, "{ not a ledger").expect("write");
    down(&host)
}

fn down_where_adb_refuses_the_stop() -> Output {
    down(&with_a_stop_adb_refuses("down-stop-refused"))
}

const ROWS: [Row; 6] = [
    Row {
        origin: "smix-adb binary.rs:check_starts (uninstall)",
        fails: "the adb of this machine cannot be started",
        cause: "host",
        says: "could not be started",
        drive: uninstall_with_an_adb_that_does_not_start,
    },
    Row {
        origin: "smix-adb packages.rs:force_stop (uninstall, adb exited)",
        fails: "adb ends `am force-stop` in failure, in its own words",
        cause: "unknown",
        says: "error: device offline",
        drive: uninstall_where_adb_refuses_the_stop,
    },
    Row {
        origin: "smix-adb packages.rs:uninstall (the device said Failure)",
        fails: "the device refuses the removal with a code that names no reason",
        cause: "unknown",
        says: "Failure [DELETE_FAILED_INTERNAL_ERROR]",
        drive: uninstall_where_the_device_refuses_the_removal,
    },
    Row {
        origin: "smix-adb binary.rs:check_starts (down)",
        fails: "the adb of this machine cannot be started",
        cause: "host",
        says: "could not be started",
        drive: down_with_an_adb_that_does_not_start,
    },
    Row {
        origin: "smix-capsule holder_gate.rs:android_gate (Unreadable)",
        fails: "whose run is on the device cannot be read from its ledger",
        cause: "host",
        says: "emulator-5996",
        drive: down_where_whose_run_it_is_does_not_read,
    },
    Row {
        origin: "smix-capsule runner_android/forwards.rs:down_verdict (adb exited)",
        fails: "adb ends `am force-stop` in failure, in its own words",
        cause: "unknown",
        says: "was not stopped (am force-stop",
        drive: down_where_adb_refuses_the_stop,
    },
];

#[test]
fn a_failed_runner_uninstall_or_down_on_android_says_whose_failure_it_is() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 6);
}
