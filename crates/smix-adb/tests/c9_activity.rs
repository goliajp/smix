//! Component names returned by Android's package manager.
use smix_adb::parse_resolved_activity;

#[test]
fn resolve_activity_preserves_the_component_android_will_launch() {
    let package = "dev.smix.fixture.variant";
    for (raw, class) in [
        (
            "dev.smix.fixture.MainActivity",
            Some("dev.smix.fixture.MainActivity"),
        ),
        (
            "dev.smix.fixture.variant.MainActivity",
            Some(".MainActivity"),
        ),
        (".MainActivity", Some(".MainActivity")),
        ("MainActivity", Some(".MainActivity")),
        ("", None),
        (".", None),
    ] {
        let brief = format!("priority=0 preferredOrder=0\n{package}/{raw}\n");
        assert_eq!(
            parse_resolved_activity(&brief, package).as_deref(),
            class,
            "{brief}"
        );
    }
    for brief in ["No activity found", "dev.other/.Main"] {
        assert_eq!(parse_resolved_activity(brief, package), None);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_filter_table_is_not_evidence_of_a_missing_launcher() {
    use smix_adb::{AdbClient, AdbError};
    use std::{fs, os::unix::fs::PermissionsExt};

    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    fs::write(
        &adb,
        r#"#!/bin/sh
[ "$*" = version ] && exit 0
[ "$1" = -s ] && [ "$2" = handset ] && [ "$3" = shell ] || exit 90
shift 3
case "$*" in
'cmd package resolve-activity --brief -c android.intent.category.LAUNCHER example.app')
    echo 'No activity found' ;;
'dumpsys user')
    echo 'Started users state: [0=RUNNING_UNLOCKED]' ;;
'dumpsys package example.app')
    echo 'device disconnected' >&2
    exit 17 ;;
*) exit 91 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    let client = AdbClient::with_binary(adb.to_str().unwrap());
    let result = client.lookup_launcher("handset", "example.app").await;
    assert!(
        matches!(
            result, Err(AdbError::NonZeroExit { code:17, ref serial, ref subcommand, ref stderr })
                if serial.as_deref() == Some("handset") && subcommand == "shell dumpsys package example.app"
                && stderr.contains("device disconnected")
        ),
        "{result:?}"
    );
}
