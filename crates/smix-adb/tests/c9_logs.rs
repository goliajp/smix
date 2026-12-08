//! Package identity and logcat arguments for both Android log consumers.
use smix_adb::logcat::{LogFormat, Logcat};

#[test]
fn dump_and_live_filters_reach_logcat_in_both_layouts() {
    let dump = Logcat {
        since: Some("1.000"),
        uid: Some(10123),
        grep: Some("Reconnect|TLS"),
        level: Some('W'),
        ..Default::default()
    };
    assert_eq!(
        dump.args("A"),
        [
            "-s",
            "A",
            "logcat",
            "-v",
            "threadtime",
            "-d",
            "-T",
            "1.000",
            "--uid=10123",
            "-e",
            "Reconnect|TLS",
            "*:W"
        ]
    );
    let stream = Logcat {
        format: LogFormat::Brief,
        uid: Some(1010123),
        follow: true,
        ..Default::default()
    };
    assert_eq!(
        stream.args("B"),
        [
            "-s",
            "B",
            "logcat",
            "-v",
            "brief",
            "-T",
            "1",
            "--uid=1010123"
        ]
    );
    assert_eq!(
        Logcat::default().args("A"),
        ["-s", "A", "logcat", "-v", "threadtime", "-d"]
    );
}

#[cfg(unix)]
#[tokio::test]
async fn package_lookup_scopes_the_user_and_preserves_failures() {
    use smix_adb::{AdbClient, AdbError};
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    let stub = dir.path().join("adb");
    fs::write(
        &stub,
        r#"#!/bin/sh
serial=$2
shift 2
[ "$*" = 'shell pm list packages --user current -U' ] || exit 64
case "$serial" in
  valid) printf '%s\n' 'package:app.extra uid:10001' 'package:app uid:1010042' ;;
  invalid) echo 'package:app uid:broken' ;;
  ambiguous) printf '%s\n' 'package:app uid:42' 'package:app uid:100042' ;;
  failed) echo 'package:app uid:42'; echo 'offline' >&2; exit 7 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    let client = AdbClient::with_binary(stub.to_str().unwrap());
    assert_eq!(
        client.package_uid("valid", "app").await.unwrap(),
        Some(1010042)
    );
    assert_eq!(client.package_uid("valid", "ap").await.unwrap(), None);
    for serial in ["invalid", "ambiguous"] {
        assert!(matches!(
            client.package_uid(serial, "app").await,
            Err(AdbError::Malformed { .. })
        ));
    }
    assert!(
        matches!(client.package_uid("failed","app").await, Err(AdbError::NonZeroExit {code:7,stderr,..}) if stderr.contains("offline"))
    );
}
