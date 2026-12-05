use super::*;

#[cfg(unix)]
#[tokio::test]
async fn launch_uses_the_component_for_the_resolved_class() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    fs::write(
        &adb,
        r#"#!/bin/sh
set -eu
case "$4" in
  cmd) cat "$(dirname "$0")/brief" ;;
  am) printf '%s\n' "$@" > "$(dirname "$0")/start"; echo 'Status: ok' ;;
  *) exit 1 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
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

#[test]
fn a_link_is_one_word_for_the_device_shell() {
    assert_eq!(shell_quoted("x://h?a=1&b=2"), "'x://h?a=1&b=2'");
    assert_eq!(shell_quoted("it's"), "'it'\\''s'");
}
