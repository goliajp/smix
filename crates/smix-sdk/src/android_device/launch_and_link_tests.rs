use super::*;

#[cfg(unix)]
#[tokio::test]
async fn launch_uses_the_component_for_the_resolved_class() {
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    super::a_device_still_starting_tests::write_executable(
        &adb,
        r#"#!/bin/sh
set -eu
case "$4" in
  cmd) cat "$(dirname "$0")/brief" ;;
  am) printf '%s\n' "$@" > "$(dirname "$0")/start"; echo 'Status: ok' ;;
  *) exit 1 ;;
esac
"#,
    );
    let control = AndroidDeviceControl::with_client(AdbClient::with_binary(adb.to_string_lossy()));
    let package = "dev.smix.fixture.variant";
    for class in ["dev.smix.fixture.variant.Main", "dev.smix.fixture.Main"] {
        fs::write(dir.path().join("brief"), format!("{package}/{class}\n")).unwrap();
        control.launch("test-serial", package).await.unwrap();
        let start = fs::read_to_string(dir.path().join("start")).unwrap();
        let args: Vec<_> = start.lines().collect();
        assert_eq!(
            args[..7],
            ["-s", "test-serial", "shell", "am", "start", "-W", "-n"]
        );
        let (app, activity) = args[7].split_once('/').unwrap();
        assert_eq!(app, package);
        let expanded = if activity.starts_with('.') {
            format!("{app}{activity}")
        } else {
            activity.to_string()
        };
        assert_eq!(expanded, class);
    }
}

/// A flow's `launchApp` with no configured activity starts the launcher the
/// device names, whole, also for a class outside the applicationId.
#[cfg(unix)]
#[tokio::test]
async fn a_launch_with_arguments_and_no_activity_starts_the_class_the_device_names() {
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    super::a_device_still_starting_tests::write_executable(
        &adb,
        r#"#!/bin/sh
set -eu
case "$4" in
  cmd) echo 'com.qualcomm.insight.cpplus/com.qualcomm.insight.nativeapp.MainActivity' ;;
  am) printf '%s\n' "$@" > "$(dirname "$0")/start"; echo 'Status: ok' ;;
  *) exit 1 ;;
esac
"#,
    );
    let control = AndroidDeviceControl::with_client(AdbClient::with_binary(adb.to_string_lossy()));
    control
        .launch_with_args("test-serial", "com.qualcomm.insight.cpplus", &[], None)
        .await
        .unwrap();
    let start = fs::read_to_string(dir.path().join("start")).unwrap();
    let args: Vec<_> = start.lines().collect();
    assert_eq!(
        args[..8],
        [
            "-s",
            "test-serial",
            "shell",
            "am",
            "start",
            "-W",
            "-n",
            "com.qualcomm.insight.cpplus/com.qualcomm.insight.nativeapp.MainActivity"
        ]
    );
}
