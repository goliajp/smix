//! A shutdown may clear the boot row only once adb confirms absence.

use smix_lease::store::{self, LeaseDir};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn shutdown_checks_the_inventory_before_releasing_the_boot_row() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let tools = root.join("platform-tools");
    fs::create_dir(&tools).unwrap();
    let adb = tools.join("adb");
    fs::write(
        &adb,
        r#"#!/bin/sh
case "$1" in
version) exit 0 ;;
devices)
    if [ -f "$SHUTDOWN_REQUESTED" ]; then
        case "$SHUTDOWN_CASE" in
        partial) echo 'List of devices attached'; echo 'device inventory unavailable' >&2; exit 7 ;;
        empty) exit 0 ;;
        raced) echo 'List of devices attached'; exit 0 ;;
        esac
    fi
    echo 'List of devices attached'
    echo 'emulator-5998 offline' ;;
-s)
    [ "$*" = '-s emulator-5998 emu kill' ] || exit 98
    touch "$SHUTDOWN_REQUESTED"
    case "$SHUTDOWN_CASE" in
    refused|raced) echo 'device refused stop' >&2; exit 9 ;;
    esac ;;
*) exit 99 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();

    let serial = "emulator-5998";
    for (case, clears_boot) in [
        ("refused", false),
        ("partial", false),
        ("empty", false),
        ("raced", true),
    ] {
        let machine = root.join(case);
        let dir = LeaseDir::at(machine.join("leases"));
        store::record_boot(&dir, serial, true).unwrap();
        let mut lease = store::read(&dir, serial).unwrap().unwrap();
        lease.holder.started_at = "previous holder of this pid".into();
        store::write(&dir, &lease).unwrap();
        let marker = machine.join("kill-requested");
        let out = Command::new(env!("CARGO_BIN_EXE_smix"))
            .args(["sim", "shutdown", "--device", serial])
            .env("ANDROID_HOME", root)
            .env("SMIX_MACHINE_DIR", &machine)
            .env("SHUTDOWN_CASE", case)
            .env("SHUTDOWN_REQUESTED", &marker)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(marker.exists(), "{case}: {out:?}");
        assert_eq!(out.status.success(), clears_boot, "{case}: {out:?}");
        let booted = store::read(&dir, serial).unwrap().is_some_and(|lease| {
            lease
                .known_resources()
                .any(|r| matches!(r, smix_lease::Resource::Booted { by_us: true }))
        });
        assert_eq!(booted, !clears_boot, "{case}");
    }
}
