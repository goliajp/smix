//! A failed encoder or transfer cannot replace an existing host recording.
use smix_adb::AdbClient;
use std::{fs, os::unix::fs::PermissionsExt};

#[tokio::test]
async fn only_a_fresh_successful_capture_replaces_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    fs::write(
        &adb,
        r#"#!/bin/sh
set -eu
work=$(dirname "$0")
mode=$(cat "$work/mode")
case "$3 $4" in
'shell mktemp')
    [ "$mode" != refuse ] || { echo 'mktemp refused' >&2; exit 14; }
    echo /data/local/tmp/smix-record-AbCd01 ;;
'shell -T')
    read -r stop
    [ "$stop" = stop ]
    [ "$mode" != encoder ] || { echo 'encoder unavailable' >&2; exit 23; } ;;
'pull '*)
    [ "$4" = /data/local/tmp/smix-record-AbCd01 ]
    printf new > "$5"
    [ "$mode" != partial ] || { echo 'transfer interrupted' >&2; exit 1; } ;;
'shell rm') echo "$6" >> "$work/removed" ;;
*) exit 99 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    let client = AdbClient::with_binary(adb.to_string_lossy());
    let dest = dir.path().join("capture & notes.mp4");
    for (mode, reason) in [
        ("refuse", Some("mktemp refused")),
        ("encoder", Some("encoder unavailable")),
        ("partial", Some("transfer interrupted")),
        ("success", None),
    ] {
        fs::write(dir.path().join("mode"), mode).unwrap();
        fs::write(&dest, "previous").unwrap();
        let result = match client.start_recording("emulator-5998", &dest).await {
            Ok(recording) => recording.finish().await,
            Err(e) => Err(e),
        };
        if let Some(reason) = reason {
            let error = result.unwrap_err().to_string();
            assert!(error.contains(reason), "{error}");
            assert_eq!(fs::read(&dest).unwrap(), b"previous");
        } else {
            result.unwrap();
            assert_eq!(fs::read(&dest).unwrap(), b"new");
        }
    }
    let removed = fs::read_to_string(dir.path().join("removed")).unwrap();
    assert_eq!(removed, "/data/local/tmp/smix-record-AbCd01\n".repeat(3));
}
