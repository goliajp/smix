//! Exercise synchronous simctl calls with an isolated executable search path.
#![cfg(unix)]

use smix_simctl::{DeviceControlError, blocking::*};
use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn simulator_lifecycle() {
    if env::var_os("SMIX_TEST_SIMCTL_LIFECYCLE").is_some() {
        check_calls();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let xcrun = dir.path().join("xcrun");
    fs::write(&xcrun, r#"#!/bin/sh
case "$*" in
  'simctl launch READY dev.fixture') test "$#" = 4 ;;
  'simctl shutdown READY') exit 0 ;;
  'simctl shutdown OFF') echo 'Unable to shutdown device in current state: Shutdown' >&2; exit 149 ;;
  *) echo 'device unavailable' >&2; exit 19 ;;
esac
"#).unwrap();
    fs::set_permissions(&xcrun, fs::Permissions::from_mode(0o755)).unwrap();
    let child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "blocking_lifecycle::simulator_lifecycle",
            "--nocapture",
        ])
        .env("PATH", dir.path())
        .current_dir(dir.path())
        .env("SMIX_TEST_SIMCTL_LIFECYCLE", "1")
        .status()
        .unwrap();
    assert!(child.success());
}

fn check_calls() {
    launch_app("READY", "dev.fixture").unwrap();
    assert!(matches!(shutdown("READY"), Ok(ShutdownOutcome::Closed)));
    assert!(matches!(shutdown("OFF"), Ok(ShutdownOutcome::AlreadyOff)));
    assert!(
        matches!(shutdown("missing"), Err(DeviceControlError::NonZeroExit {code: 19, stderr, ..}) if stderr == "device unavailable")
    );
    assert!(
        matches!(launch_app("missing", "dev.fixture"), Err(DeviceControlError::NonZeroExit {code: 19, argv, ..}) if argv == ["xcrun", "simctl", "launch", "missing", "dev.fixture"])
    );
    fs::remove_file("xcrun").unwrap();
    assert!(matches!(
        shutdown("READY"),
        Err(DeviceControlError::Spawn(_))
    ));
}
