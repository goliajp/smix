//! Reclaim must distinguish an absent process from a failed device query.
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn reclaim_reports_absence_only_for_a_silent_pidof_miss() {
    let dir = tempfile::tempdir().unwrap();
    let tools = dir.path().join("platform-tools");
    fs::create_dir(&tools).unwrap();
    let adb = tools.join("adb");
    fs::write(
        &adb,
        r#"#!/bin/sh
[ "$1" != version ] || exit 0
[ "$1 $2 $3 $4" = '-s emulator-5998 shell pidof' ] || exit 99
case "$MODE" in
absent) exit 1 ;;
offline) echo 'device offline' >&2; exit 1 ;;
refused) echo 'permission denied'; exit 1 ;;
malformed) echo unknown ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    for (mode, expected) in [
        ("absent", "not running: dev.smix.fixture"),
        ("offline", "device offline"),
        ("refused", "permission denied"),
        ("malformed", "pidof did not return process IDs"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_smix"))
            .args([
                "sim",
                "terminate",
                "--device",
                "emulator-5998",
                "--app",
                "dev.smix.fixture",
                "--reclaim",
            ])
            .env("ANDROID_HOME", dir.path())
            .env("SMIX_MACHINE_DIR", dir.path().join("machine"))
            .env("MODE", mode)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), mode == "absent", "{out:?}");
        let stream = if out.status.success() {
            out.stdout
        } else {
            out.stderr
        };
        assert!(
            String::from_utf8_lossy(&stream).contains(expected),
            "{stream:?}"
        );
    }
}
