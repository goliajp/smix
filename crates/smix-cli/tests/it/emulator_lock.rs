//! Lock succeeds only after Android reports the screen and keyguard state.
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn lock_waits_for_both_readbacks_and_rejects_an_unknown_setting() {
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
            assert!(!out.status.success(), "{out:?}");
            assert!(String::from_utf8_lossy(&out.stderr).contains("expected true or false"));
        }
    }
}
