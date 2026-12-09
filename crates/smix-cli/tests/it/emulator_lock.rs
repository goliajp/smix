//! Lock succeeds only after Android reports the screen and keyguard state.
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn lock_waits_for_both_readbacks_and_does_not_take_an_unknown_setting_as_locked() {
    let dir = tempfile::tempdir().unwrap();
    let tools = dir.path().join("platform-tools");
    fs::create_dir(&tools).unwrap();
    let adb = tools.join("adb");
    fs::write(
        &adb,
        r#"#!/bin/sh
case "$*" in
version | '-s emulator-5998 shell input keyevent KEYCODE_SLEEP') ;;
'-s emulator-5998 shell dumpsys power')
    if [ -e power ]; then echo mWakefulness=Asleep; else touch power; echo unknown; fi ;;
'-s emulator-5998 shell locksettings get-disabled') echo "$SETTING" ;;
'-s emulator-5998 shell dumpsys window')
    if [ -e hidden ]; then touch shown; echo isKeyguardShowing=true
    else touch hidden; echo isKeyguardShowing=false; fi ;;
*) exit 99 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    for setting in ["false", "unavailable"] {
        let work = dir.path().join(setting);
        fs::create_dir(&work).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_smix"))
            .args(["sim", "lock", "--device", "emulator-5998"])
            .env("ANDROID_HOME", dir.path())
            .env("SMIX_MACHINE_DIR", work.join("machine"))
            .env("SETTING", setting)
            .current_dir(&work)
            .output()
            .unwrap();
        if setting == "false" {
            assert!(out.status.success(), "{out:?}");
            assert!(work.join("shown").exists(), "{out:?}");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).trim(),
                "lock: emulator-5998 locked"
            );
        } else {
            // the screen was put to sleep; a setting that cannot be read
            // leaves the lock unverified, it does not undo the sleep
            assert!(out.status.success(), "{out:?}");
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(!said.contains("locked"), "{out:?}");
            let unverified = said
                .lines()
                .find(|line| line.trim_start().starts_with("not verified: "))
                .unwrap_or_else(|| panic!("no line says the lock was not verified: {out:?}"));
            assert!(unverified.contains("expected true or false"), "{out:?}");
        }
    }
}
