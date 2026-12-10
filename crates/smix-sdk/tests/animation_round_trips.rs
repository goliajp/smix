//! A run's animation hold and release, counted in device shells.
#![cfg(unix)]

use smix_adb::AdbClient;
use smix_sdk::{AndroidDeviceControl, DeviceControl};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::{fs, os::unix::fs::PermissionsExt};

const KEYS: [&str; 3] = smix_adb::settings::ANIMATION_SCALES;
const GETS: &str = "settings get global window_animation_scale \
                    && settings get global transition_animation_scale \
                    && settings get global animator_duration_scale";

const ADB: &str = r#"#!/bin/sh
[ "$1" = -s ] || exit 90
[ "$3" = shell ] || exit 91
cd "$(dirname "$0")/$2" || exit 1
printf '%s\n' "$4" >> calls
settings() {
    case "$1" in
        get)
            if [ -f refuse-get ]; then echo 'settings denied' >&2; return 17; fi
            if [ -f "$3" ]; then cat "$3"; else echo null; fi ;;
        delete) [ -f ignore-writes ] || rm -f "$3"; echo "Deleted 1 rows" ;;
        put)
            if [ -f ignore-writes ]; then return 0; fi
            if [ -f refuse-last-zero ] && [ "$3" = animator_duration_scale ] && [ "$4" = 0 ]; then
                echo 'put denied' >&2; return 23
            fi
            printf '%s\n' "$4" > "$3" ;;
        *) return 99 ;;
    esac
}
eval "$4"
"#;

// set up while no test holds it, so before any of them spawns or reads the
// environment: the record directory comes from the environment, and a script
// a forked sibling still holds open for writing cannot be executed. the tests
// own it between them, since a static is never dropped: the last one to end
// removes it
fn machine() -> Arc<tempfile::TempDir> {
    static DIR: Mutex<Weak<tempfile::TempDir>> = Mutex::new(Weak::new());
    let mut shared = DIR.lock().unwrap();
    if let Some(dir) = shared.upgrade() {
        return dir;
    }
    let dir = Arc::new(tempfile::tempdir().unwrap());
    unsafe { std::env::set_var("SMIX_MACHINE_DIR", dir.path()) };
    let adb = dir.path().join("adb");
    fs::write(&adb, ADB).unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    *shared = Arc::downgrade(&dir);
    dir
}

struct Device {
    machine: Arc<tempfile::TempDir>,
    dir: PathBuf,
    control: AndroidDeviceControl,
    serial: &'static str,
}

impl Device {
    /// window 1.0, transition absent, animator 0.5
    fn new(serial: &'static str) -> Self {
        let machine = machine();
        let adb = machine.path().join("adb");
        let dir = machine.path().join(serial);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(KEYS[0]), "1.0\n").unwrap();
        fs::write(dir.join(KEYS[2]), "0.5\n").unwrap();
        let control =
            AndroidDeviceControl::with_client(AdbClient::with_binary(adb.to_string_lossy()));
        Self {
            machine,
            dir,
            control,
            serial,
        }
    }

    fn flag(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.flag("calls"))
            .map(|s| s.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    fn shown(&self) -> [Option<String>; 3] {
        KEYS.map(|k| {
            fs::read_to_string(self.flag(k))
                .ok()
                .map(|v| v.trim().to_owned())
        })
    }

    fn record(&self) -> PathBuf {
        self.machine
            .path()
            .join("held-settings")
            .join(format!("{}.json", self.serial))
    }

    async fn quiet(&self, on: bool) -> Result<(), String> {
        self.control
            .set_animations_quiet(self.serial, on)
            .await
            .map_err(|e| format!("{e} {e:?}"))
    }
}

fn originals() -> [Option<String>; 3] {
    [Some("1.0".into()), None, Some("0.5".into())]
}

#[tokio::test]
async fn a_hold_and_its_release_are_three_device_shells() {
    let device = Device::new("three-shells");
    device.quiet(true).await.unwrap();
    assert_eq!(device.shown(), ["0", "0", "0"].map(|v| Some(v.to_owned())));
    assert!(device.record().exists());
    device.quiet(false).await.unwrap();
    assert_eq!(device.shown(), originals());
    assert!(!device.record().exists());
    assert_eq!(
        device.calls(),
        [
            GETS.to_owned(),
            format!(
                "settings put global window_animation_scale '0' \
                 && settings put global transition_animation_scale '0' \
                 && settings put global animator_duration_scale '0' && echo --smix-read-back-- && {GETS}"
            ),
            format!(
                "settings put global window_animation_scale '1.0' \
                 && settings delete global transition_animation_scale \
                 && settings put global animator_duration_scale '0.5' && echo --smix-read-back-- && {GETS}"
            ),
        ]
    );
}

#[tokio::test]
async fn a_failed_read_writes_nothing() {
    let device = Device::new("failed-read");
    fs::write(device.flag("refuse-get"), "").unwrap();
    let err = device.quiet(true).await.unwrap_err();
    assert!(err.contains("settings denied"), "{err}");
    assert_eq!(device.calls(), [GETS]);
    assert_eq!(device.shown(), originals());
    assert!(!device.record().exists());
}

#[tokio::test]
async fn a_partly_applied_quiet_is_rolled_back() {
    let device = Device::new("partly-applied");
    fs::write(device.flag("refuse-last-zero"), "").unwrap();
    let err = device.quiet(true).await.unwrap_err();
    assert!(err.contains("put denied"), "{err}");
    assert_eq!(device.shown(), originals());
    assert!(!device.record().exists());
    assert_eq!(device.calls().len(), 3);
}

#[tokio::test]
async fn an_ignored_restore_keeps_the_originals_for_a_later_release() {
    let device = Device::new("ignored-restore");
    device.quiet(true).await.unwrap();
    fs::write(device.flag("ignore-writes"), "").unwrap();
    let err = device.quiet(false).await.unwrap_err();
    assert!(err.contains("after restore"), "{err}");
    assert!(device.record().exists());
    fs::remove_file(device.flag("ignore-writes")).unwrap();
    device.quiet(false).await.unwrap();
    assert_eq!(device.shown(), originals());
    assert!(!device.record().exists());
    assert_eq!(device.calls().len(), 4);
}

#[tokio::test]
async fn a_quiet_the_device_ignores_is_refused_and_put_back() {
    let device = Device::new("ignored-quiet");
    fs::write(device.flag("ignore-writes"), "").unwrap();
    let err = device.quiet(true).await.unwrap_err();
    assert!(err.contains("animations were not quietened"), "{err}");
    assert_eq!(device.shown(), originals());
    assert!(!device.record().exists());
    assert_eq!(device.calls().len(), 3);
}
