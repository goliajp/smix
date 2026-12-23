//! A phone's opt-in is what the device registry says when an action is
//! about to happen: one process, one `App`, and a registry that somebody
//! else writes to between its actions.
//!
//! Its own test binary with one test: it sets `SMIX_MACHINE_DIR`, which
//! other tests in a shared binary would read. The phone is made up and adb
//! is a stand-in that writes down what it was asked.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use smix_adb::AdbClient;
use smix_sdk::{AndroidDeviceControl, App, Cause, HttpRunnerClient, SimctlDriver};
use smix_simctl::registry::{RegisteredSim, SimRegistry};

const PHONE: &str = "FAKEPHONE01";

fn write_opt_in(book: &Path, allowed: bool) {
    let row: RegisteredSim = serde_json::from_value(serde_json::json!({
        "deviceName": "made-up", "kind": "physicalAndroid", "udid": PHONE,
        "runtime": "", "deviceType": "",
    }))
    .expect("a registry row");
    SimRegistry::register(book, "made-up", row).expect("registered");
    if allowed {
        SimRegistry::allow_destructive(book, PHONE).expect("grant");
    } else {
        SimRegistry::revoke_destructive(book, PHONE).expect("revoke");
    }
}

fn stand_in_adb(dir: &Path) -> AdbClient {
    let adb = dir.join("adb");
    std::fs::write(&adb, "#!/bin/sh\necho \"$*\" >> \"$0.log\"\necho Success\n")
        .expect("the stand-in is written");
    std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).expect("made to run");
    AdbClient::with_binary(adb.to_str().expect("a utf-8 path"))
}

fn uninstalls(dir: &Path) -> usize {
    let log = std::fs::read_to_string(dir.join("adb.log")).unwrap_or_default();
    log.lines().filter(|l| l.contains("uninstall")).count()
}

#[test]
fn what_is_on_disk_decides_each_action_of_one_process() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let book = dir.path().join("devices");
    // SAFETY: this binary has one test and it has started no thread yet.
    unsafe {
        std::env::set_var("SMIX_MACHINE_DIR", dir.path());
        std::env::remove_var("SMIX_SIMS_JSON");
    }
    // a checkout's own book is looked for from the working directory up
    std::env::set_current_dir(dir.path()).expect("the temp dir is entered");

    let adb = stand_in_adb(dir.path());
    let driver = SimctlDriver::new(HttpRunnerClient::with_base("http://127.0.0.1:1"));
    let control = AndroidDeviceControl::with_client(adb);
    let app = App::new_with(Box::new(driver), Box::new(control)).with_udid(PHONE);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");

    let mut sent = 0;
    for (n, allowed) in [true, false, true, true, false].into_iter().enumerate() {
        write_opt_in(&book, allowed);
        let answered = runtime.block_on(app.uninstall("com.example.app"));
        let at = format!("action {n}, the registry says {allowed}: {answered:?}");
        sent += usize::from(allowed);
        assert_eq!(answered.is_ok(), allowed, "{at}");
        assert_eq!(uninstalls(dir.path()), sent, "{at}");
        if let Err(refused) = answered {
            assert_eq!(refused.cause, Cause::Flow, "{at}");
            assert!(refused.message.contains("allow-destructive"), "{at}");
        }
    }
    assert_eq!(sent, 3);

    SimRegistry::unregister(&book, "made-up").expect("unregistered");
    let gone = runtime
        .block_on(app.uninstall("com.example.app"))
        .expect_err("a phone nobody registers any more");
    assert!(
        gone.message.contains("Nothing has registered it"),
        "{gone:?}"
    );
    assert_eq!(uninstalls(dir.path()), sent);
}
