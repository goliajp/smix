//! `smix_use` on the Android device this session already drives keeps the
//! runner, when it is this session's to drive, for the app named, and sees the
//! app in front. Anything else is a bring-up's to put right, or refused.
//!
//! It runs again as its own process: the ledgers and adb are the process's.

use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::plain_runner::{Answer, runner};
use serde_json::json;
use smix_lease::store::{LeaseDir, read, record_boot, set_holder};
use smix_mcp::device_hold::already_driving;
use smix_mcp::{Target, app_for};
use smix_sdk::App;
use smix_simctl::registry::DeviceKind;
use std::path::Path;

const CASE: &str = "SMIX_TEST_KEPT_MACHINE";
const NAME: &str = "an_android_runner_already_up_is_kept::a_runner_is_kept_only_for_the_app_it_\
                    drives_and_a_device_that_is_ours";
const APP: &str = "com.example.app";
const LAUNCHER: &str = "com.example.launcher";

#[test]
fn a_runner_is_kept_only_for_the_app_it_drives_and_a_device_that_is_ours() {
    if let Some(machine) = std::env::var_os(CASE) {
        tokio::runtime::Runtime::new()
            .expect("a runtime")
            .block_on(each_way(Path::new(&machine)));
        return;
    }
    let machine = tempfile::tempdir().expect("tempdir");
    let out = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", NAME])
        .env("HOME", machine.path())
        .env("SMIX_MACHINE_DIR", machine.path())
        .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env_remove("ANDROID_SDK_ROOT")
        .env(CASE, machine.path())
        .output()
        .expect("the test binary runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}

/// An `App` on `serial` that drives [`APP`], its runner seeing that app.
async fn driving(serial: &str) -> (Target, App) {
    driving_seen(serial, json!([{"package": APP}, {"package": LAUNCHER}])).await
}

async fn driving_seen(serial: &str, windows: serde_json::Value) -> (Target, App) {
    let windows = json!({ "windows": windows }).to_string();
    let (port, _) = runner(
        &[
            ("/health", Answer::new("200 OK", r#"{"ok":true}"#)),
            ("/windows", Answer::new("200 OK", windows)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let target = Target {
        id: serial.to_string(),
        kind: DeviceKind::Emulator,
        port,
    };
    let mut app = app_for(&target);
    if let Err(e) = app.attach_in_place(APP, false).await {
        panic!("{}", e.message);
    }
    (target, app)
}

async fn each_way(machine: &Path) {
    let leases = LeaseDir::at(machine.join("leases"));
    let front = |package: &'static str| move |_: &str| Some(package.to_string());

    let ours = "emulator-6600";
    record_boot(&leases, ours, true).expect("record the boot");
    let (target, mut app) = driving(ours).await;
    let other = already_driving(&target, "com.example.second", Some(&mut app), front(APP));
    assert_eq!(other, Ok(false), "another app than the one driven");
    assert_eq!(already_driving(&target, APP, None, front(APP)), Ok(false));
    assert!(!app.holds_device_lease(), "taken for an app not driven");
    let kept = already_driving(&target, APP, Some(&mut app), front(APP));
    assert_eq!(kept, Ok(true));
    assert!(app.holds_device_lease());
    let lease = read(&leases, ours).expect("reads").expect("a ledger");
    assert_eq!(lease.holder.pid, std::process::id());
    let (stale, mut blind) = driving_seen(ours, json!([{"package": LAUNCHER}])).await;
    let behind = already_driving(&stale, APP, Some(&mut blind), front(APP));
    assert_eq!(
        behind,
        Ok(false),
        "a runner that does not see the front app"
    );

    let home = already_driving(&target, APP, Some(&mut app), front(LAUNCHER));
    assert_eq!(home, Ok(false), "seen by the runner, and not in front");

    let taken = StandIn::called("took-it-over", machine);
    set_holder(&leases, ours, taken.proc.clone()).expect("record the holder");
    let why = already_driving(&target, APP, Some(&mut app), front(APP)).expect_err("taken over");
    assert!(why.contains(&taken.proc.pid.to_string()), "{why}");

    let nobody_s = "emulator-6602";
    let (target, mut app) = driving(nobody_s).await;
    let why = already_driving(&target, APP, Some(&mut app), front(APP)).expect_err("no record");
    assert!(why.contains("was not started by smix"), "{why}");
    assert!(!app.holds_device_lease());

    let theirs = "emulator-6604";
    let holder = StandIn::called("somebody", machine);
    record_boot(&leases, theirs, true).expect("record the boot");
    set_holder(&leases, theirs, holder.proc.clone()).expect("record the holder");
    let (target, mut app) = driving(theirs).await;
    let why = already_driving(&target, APP, Some(&mut app), front(APP)).expect_err("held");
    assert!(why.contains(&holder.proc.pid.to_string()), "{why}");
    assert!(!app.holds_device_lease());
}
