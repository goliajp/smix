//! Android notification reads distinguish missing evidence from an empty shade.
#![cfg(unix)]

use smix_adb::{AdbClient, AdbError};
use smix_sdk::android_notifications::read;
use std::{fs, os::unix::fs::PermissionsExt};

#[tokio::test]
async fn notification_state_uses_the_actual_section_and_focused_window() {
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    fs::write(
        &adb,
        r#"#!/bin/sh
[ "$1" = -s ] || exit 90
serial=$2
shift 2
case "$*" in
'shell dumpsys notification --noredact')
    case "$serial" in
    empty) echo '  Notification List:' ;;
    invalid) echo '    Notification List:' ;;
    refused) echo 'permission denied' >&2; exit 7 ;;
    esac ;;
'shell dumpsys window')
    case "$serial" in
    app) echo '  mCurrentFocus=Window{1 u0 example/.NotificationShadeActivity}' ;;
    shade) echo '  mCurrentFocus=null'; echo '  mCurrentFocus=Window{2 u10 NotificationShade}' ;;
    changing) if [ -f "$0.seen" ]; then echo '  mCurrentFocus=Window{2 u10 NotificationShade}'
              else touch "$0.seen"; echo '  mCurrentFocus=null'; fi ;;
    missing) echo '  mCurrentFocus=null' ;;
    esac ;;
'shell cmd statusbar expand-notifications')
    [ "$serial" = shade ] || exit 19 ;;
*) exit 91 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    let client = AdbClient::with_binary(adb.to_str().unwrap());
    assert!(read(&client, "empty").await.unwrap().is_empty());
    assert!(matches!(
        read(&client, "invalid").await,
        Err(AdbError::Malformed { .. })
    ));
    assert!(matches!(
        read(&client, "refused").await,
        Err(AdbError::NonZeroExit { code: 7, .. })
    ));
    assert!(!client.notification_shade_focused("app").await.unwrap());
    assert!(client.notification_shade_focused("shade").await.unwrap());
    assert!(matches!(
        client.notification_shade_focused("missing").await,
        Err(AdbError::Malformed { .. })
    ));
    assert!(client.notification_shade_focused("changing").await.unwrap());
    client.expand_notifications("shade").await.unwrap();
    assert!(matches!(
        client.expand_notifications("refused").await,
        Err(AdbError::NonZeroExit { code: 19, .. })
    ));
}
