//! Exercise the actual batched shell program, including failures before its last command.
use std::{fs, os::unix::fs::PermissionsExt};

#[tokio::test]
async fn scales_preserve_values_and_propagate_each_settings_exit() {
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    fs::write(&adb, r#"#!/bin/sh
cd "$(dirname "$0")" || exit 1
settings() {
    case "$1" in
        get)
            if [ "$3" = transition_animation_scale ] && [ -f refuse ]; then echo 'settings denied' >&2; return 17; fi
            if [ -f "$3" ]; then cat "$3"; else echo null; fi ;;
        delete) rm -f "$3" ;;
        put) printf '%s\n' "$4" > "$3" ;;
        *) return 99 ;;
    esac
}
eval "$4"
"#).unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    let client = smix_adb::AdbClient::with_binary(adb.to_string_lossy());
    let keys = smix_adb::settings::ANIMATION_SCALES;
    let values = [Some("1.0".into()), None, Some(String::new())];
    let mut scales = keys.map(str::to_owned).into_iter().zip(values).collect();
    client
        .write_animation_scales("device", &scales)
        .await
        .unwrap();
    assert_eq!(client.animation_scales("device").await.unwrap(), scales);
    scales.insert(keys[2].into(), Some("it's $(touch injected)".into()));
    client
        .write_animation_scales("device", &scales)
        .await
        .unwrap();
    assert_eq!(client.animation_scales("device").await.unwrap(), scales);
    assert!(!dir.path().join("injected").exists());
    fs::write(dir.path().join("refuse"), "").unwrap();
    let err = client.animation_scales("device").await.unwrap_err();
    assert!(
        matches!(err, smix_adb::AdbError::NonZeroExit { code: 17, ref stderr, .. } if stderr.contains("settings denied")),
        "{err}"
    );
}
