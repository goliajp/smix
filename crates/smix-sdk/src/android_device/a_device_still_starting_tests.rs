//! What `launch` says of a device whose system is still starting: not
//! that the app has no launcher, and not that a credential was not entered.
#![cfg(unix)]

use super::*;

/// Write `script` to `path` as a program a test can run.
///
/// A child writes it: a file this process opens for writing is also held
/// open, until its exec, by any child another test's thread forks in the
/// meantime, and Linux refuses to exec a file that is open for writing.
pub(super) fn write_executable(path: &std::path::Path, script: &str) {
    let wrote = std::process::Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(path)
        .arg(script)
        .status()
        .unwrap();
    assert!(wrote.success(), "{wrote}");
}

/// The error `launch` ends in on a device whose shell answers each query
/// with the given script lines; any other call exits 91.
pub(super) async fn launch(answers: &[(&str, &str)]) -> DeviceControlError {
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    let mut script = String::from(
        "#!/bin/sh\n[ \"$*\" = version ] && exit 0\n\
         [ \"$1 $2 $3\" = '-s emulator-6554 shell' ] || exit 90\n\
         shift 3\ncase \"$*\" in\n",
    );
    for (query, lines) in answers {
        script.push_str(&format!("'{query}')\n{lines} ;;\n"));
    }
    script.push_str("*) exit 91 ;;\nesac\n");
    write_executable(&adb, &script);
    AndroidDeviceControl::with_client(AdbClient::with_binary(adb.to_string_lossy()))
        .launch("emulator-6554", "example.app")
        .await
        .expect_err("nothing here says how the app is started")
}

pub(super) const RESOLVE: &str =
    "cmd package resolve-activity --brief -c android.intent.category.LAUNCHER example.app";
const NOT_A_LAUNCHER: &str = "has no MAIN activity";
const NOT_A_CREDENTIAL: &str = "is locked";

#[tokio::test]
async fn a_system_whose_package_service_is_not_there_is_not_an_app_without_a_launcher() {
    let error = launch(&[
        (
            RESOLVE,
            "echo \"cmd: Can't find service: package\" >&2; exit 20",
        ),
        ("dumpsys user", "echo \"Can't find service: user\" >&2"),
        (
            "dumpsys package example.app",
            "echo \"Can't find service: package\" >&2",
        ),
    ])
    .await;
    assert!(
        matches!(error, DeviceControlError::DeviceStarting { .. }),
        "{error:?}"
    );
    let said = error.to_string();
    assert!(
        said.starts_with(
            "emulator-6554 has not finished starting, so how example.app is started could \
             not be read: "
        ),
        "{said}"
    );
    for reading in [
        format!("`{RESOLVE}` answered exit 20 with \"cmd: Can't find service: package\""),
        "`dumpsys user` answered \"Can't find service: user\"".to_string(),
        "`dumpsys package example.app` answered \"Can't find service: package\"".to_string(),
    ] {
        assert!(said.contains(&reading), "{reading}\n{said}");
    }
    assert!(!said.contains(NOT_A_LAUNCHER), "{said}");
}

#[tokio::test]
async fn a_user_locked_before_the_device_has_booted_is_not_a_credential_nobody_entered() {
    let error = launch(&[
        (RESOLVE, "echo 'No activity found'"),
        (
            "dumpsys user",
            "echo '  Started users state: [0=RUNNING_LOCKED]'",
        ),
        ("getprop sys.boot_completed", "echo"),
    ])
    .await;
    assert!(
        matches!(error, DeviceControlError::DeviceStarting { .. }),
        "{error:?}"
    );
    let said = error.to_string();
    assert!(
        said.contains("`dumpsys user` answered \"Started users state: [0=RUNNING_LOCKED]\"")
            && said.contains("`getprop sys.boot_completed` answered nothing"),
        "{said}"
    );
    assert!(!said.contains(NOT_A_CREDENTIAL), "{said}");
}

#[tokio::test]
async fn the_verdicts_that_were_true_before_are_still_said() {
    let locked = launch(&[
        (RESOLVE, "echo 'No activity found'"),
        (
            "dumpsys user",
            "echo '  Started users state: [0=RUNNING_LOCKED]'",
        ),
        ("getprop sys.boot_completed", "echo 1"),
        ("dumpsys lock_settings", "echo '    CredentialType: PIN'"),
    ])
    .await;
    assert!(locked.to_string().contains(NOT_A_CREDENTIAL), "{locked}");
    let no_launcher = launch(&[
        (RESOLVE, "echo 'No activity found'"),
        (
            "dumpsys user",
            "echo '  Started users state: [0=RUNNING_UNLOCKED]'",
        ),
        (
            "dumpsys package example.app",
            "echo 'Activity Resolver Table:'; echo '  Non-Data Actions:'; \
             echo 'Packages:'; echo '  Package [example.app] (fb0956):'",
        ),
    ])
    .await;
    assert!(
        no_launcher.to_string().contains(NOT_A_LAUNCHER),
        "{no_launcher}"
    );
}

/// `launch` on a booted device whose user is `RUNNING_LOCKED` and whose
/// `dumpsys lock_settings` runs `lock_settings`.
async fn booted_and_locked(lock_settings: &str) -> DeviceControlError {
    launch(&[
        (RESOLVE, "echo 'No activity found'"),
        (
            "dumpsys user",
            "echo '  Started users state: [0=RUNNING_LOCKED]'",
        ),
        ("getprop sys.boot_completed", "echo 1"),
        ("dumpsys lock_settings", lock_settings),
    ])
    .await
}

#[tokio::test]
async fn a_locked_user_without_a_credential_is_a_device_still_starting() {
    // Android 14 and later print `NONE`, 11 to 13 `None`
    for none in ["NONE", "None"] {
        let error = booted_and_locked(&format!("echo '    CredentialType: {none}'")).await;
        let said = error.to_string();
        assert!(!said.contains(NOT_A_CREDENTIAL), "{said}");
        assert!(
            said.starts_with("emulator-6554 has not finished starting")
                && said.contains("`getprop sys.boot_completed` answered \"1\"")
                && said.contains(&format!(
                    "`dumpsys lock_settings` answered \"CredentialType: {none}\""
                )),
            "{said}"
        );
    }
}

#[tokio::test]
async fn a_locked_user_whose_credential_was_not_read_is_neither_locked_nor_starting() {
    for (unread, answered) in [
        ("true", "nothing"),
        (
            "echo '    CredentialType: UNKNOWN_7'",
            "\"CredentialType: UNKNOWN_7\"",
        ),
        (
            "echo \"Can't find service: lock_settings\" >&2; exit 20",
            "exit 20 with \"Can't find service: lock_settings\"",
        ),
    ] {
        let error = booted_and_locked(unread).await;
        let said = error.to_string();
        assert!(!said.contains(NOT_A_CREDENTIAL), "{said}");
        assert!(!said.contains("has not finished starting"), "{said}");
        assert!(
            said.contains("whether one is set was not read")
                && said.contains("[0=RUNNING_LOCKED]")
                && said.contains(&format!("`dumpsys lock_settings` answered {answered}")),
            "{said}"
        );
        let failure = crate::simctl_to_failure(error);
        assert_eq!(
            (failure.code, failure.cause),
            (
                smix_error::FailureCode::AppNotRunning,
                smix_error::Cause::Device
            )
        );
    }
}
