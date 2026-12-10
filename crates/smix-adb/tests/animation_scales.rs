//! Exercise the actual batched shell program, including failures before its last command.
use smix_adb::{AdbClient, AdbError, settings::ANIMATION_SCALES as KEYS};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::{fs, os::unix::fs::PermissionsExt};

type Scales = BTreeMap<String, Option<String>>;

const ADB: &str = r#"#!/bin/sh
cd "$2" || exit 1
printf '%s\n' "$4" >> calls
settings() {
    case "$1" in
        get)
            if [ "$3" = transition_animation_scale ] && [ -f refuse ]; then echo 'settings denied' >&2; return 17; fi
            if [ "$3" = animator_duration_scale ] && [ -f short ]; then return 0; fi
            if [ -f "$3" ]; then cat "$3"; else echo null; fi ;;
        delete) rm -f "$3"; echo "Deleted 1 rows" ;;
        put)
            if [ -f refuse-put ]; then echo 'put denied' >&2; return 23; fi
            if [ -f noisy ]; then echo written; fi
            printf '%s\n' "$4" > "$3" ;;
        *) return 99 ;;
    esac
}
eval "$4"
"#;

// written while no test holds it, so before any of them spawns: a script a
// forked sibling still holds open for writing cannot be executed. the tests
// own it between them, since a static is never dropped: the last one to end
// removes it
fn adb() -> Arc<tempfile::TempDir> {
    static DIR: Mutex<Weak<tempfile::TempDir>> = Mutex::new(Weak::new());
    let mut shared = DIR.lock().unwrap();
    if let Some(dir) = shared.upgrade() {
        return dir;
    }
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let adb = dir.path().join("adb");
    fs::write(&adb, ADB).unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    *shared = Arc::downgrade(&dir);
    dir
}

/// a device whose state is a directory, addressed by using its path as the
/// serial; the last value keeps the script for as long as the client runs it
fn device() -> (tempfile::TempDir, AdbClient, Arc<tempfile::TempDir>) {
    let adb = adb();
    let client = AdbClient::with_binary(adb.path().join("adb").to_string_lossy());
    (tempfile::tempdir().unwrap(), client, adb)
}

fn serial(dir: &tempfile::TempDir) -> &str {
    dir.path().to_str().unwrap()
}

fn scales(values: [Option<&str>; 3]) -> Scales {
    KEYS.into_iter()
        .zip(values)
        .map(|(k, v)| (k.to_owned(), v.map(str::to_owned)))
        .collect()
}

fn calls(dir: &Path) -> Vec<String> {
    fs::read_to_string(dir.join("calls"))
        .map(|s| s.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

#[tokio::test]
async fn scales_preserve_values_and_propagate_each_settings_exit() {
    let (dir, client, _adb) = device();
    let mut wanted = scales([Some("1.0"), None, Some("")]);
    let seen = client
        .write_animation_scales(serial(&dir), &wanted)
        .await
        .unwrap();
    assert_eq!(seen, wanted);
    assert_eq!(client.animation_scales(serial(&dir)).await.unwrap(), wanted);
    wanted.insert(KEYS[2].into(), Some("it's $(touch injected)".into()));
    let seen = client
        .write_animation_scales(serial(&dir), &wanted)
        .await
        .unwrap();
    assert_eq!(seen, wanted);
    assert!(!dir.path().join("injected").exists());
    fs::write(dir.path().join("refuse"), "").unwrap();
    let err = client.animation_scales(serial(&dir)).await.unwrap_err();
    assert!(
        matches!(err, AdbError::NonZeroExit { code: 17, ref stderr, .. } if stderr.contains("settings denied")),
        "{err}"
    );
}

#[tokio::test]
async fn a_write_and_its_read_back_share_one_shell() {
    let (dir, client, _adb) = device();
    let wanted = scales([Some("0"), None, Some("0.5")]);
    let seen = client
        .write_animation_scales(serial(&dir), &wanted)
        .await
        .unwrap();
    assert_eq!(seen, wanted);
    assert_eq!(
        calls(dir.path()),
        ["settings put global window_animation_scale '0' \
             && settings delete global transition_animation_scale \
             && settings put global animator_duration_scale '0.5' \
             && echo --smix-read-back-- \
             && settings get global window_animation_scale \
             && settings get global transition_animation_scale \
             && settings get global animator_duration_scale"]
    );
}

#[tokio::test]
async fn a_partial_write_reads_back_all_three() {
    let (dir, client, _adb) = device();
    fs::write(dir.path().join(KEYS[0]), "1.0\n").unwrap();
    let only: Scales = [(KEYS[2].to_owned(), Some("2".to_owned()))].into();
    let seen = client
        .write_animation_scales(serial(&dir), &only)
        .await
        .unwrap();
    assert_eq!(seen, scales([Some("1.0"), None, Some("2")]));
    assert_eq!(calls(dir.path()).len(), 1);
}

#[tokio::test]
async fn an_empty_write_only_reads() {
    let (dir, client, _adb) = device();
    let seen = client
        .write_animation_scales(serial(&dir), &Scales::new())
        .await
        .unwrap();
    assert_eq!(seen, scales([None, None, None]));
    let calls = calls(dir.path());
    assert_eq!(calls.len(), 1);
    assert!(!calls[0].contains("put") && !calls[0].contains("delete"));
}

#[tokio::test]
async fn a_short_read_back_is_malformed() {
    let (dir, client, _adb) = device();
    fs::write(dir.path().join("short"), "").unwrap();
    let err = client
        .write_animation_scales(serial(&dir), &scales([Some("0"), Some("0"), Some("0")]))
        .await
        .unwrap_err();
    assert!(
        matches!(err, AdbError::Malformed { ref detail, .. } if detail.contains(serial(&dir))),
        "{err}"
    );
    assert_eq!(calls(dir.path()).len(), 1);
}

#[tokio::test]
async fn what_the_writes_print_is_not_read_as_a_scale() {
    let (dir, client, _adb) = device();
    fs::write(dir.path().join("noisy"), "").unwrap();
    for wanted in [
        scales([Some("0"), Some("0"), Some("0")]),
        scales([None, Some("1.0"), None]),
    ] {
        let seen = client
            .write_animation_scales(serial(&dir), &wanted)
            .await
            .unwrap();
        assert_eq!(seen, wanted);
    }
    assert_eq!(calls(dir.path()).len(), 2);
}

#[tokio::test]
async fn a_refused_write_is_the_adb_error_and_reads_nothing_back() {
    let (dir, client, _adb) = device();
    fs::write(dir.path().join("refuse-put"), "").unwrap();
    let err = client
        .write_animation_scales(serial(&dir), &scales([Some("0"), Some("0"), Some("0")]))
        .await
        .unwrap_err();
    assert!(
        matches!(err, AdbError::NonZeroExit { code: 23, ref stderr, .. } if stderr.contains("put denied")),
        "{err}"
    );
    assert_eq!(calls(dir.path()).len(), 1);
}

#[tokio::test]
async fn an_unknown_scale_is_refused_before_any_shell() {
    let (dir, client, _adb) = device();
    let unknown: Scales = [("font_scale".to_owned(), Some("2".to_owned()))].into();
    let err = client
        .write_animation_scales(serial(&dir), &unknown)
        .await
        .unwrap_err();
    assert!(matches!(err, AdbError::Malformed { .. }), "{err}");
    assert!(calls(dir.path()).is_empty());
}
