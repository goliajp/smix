use super::*;
use smix_adb::NoAnswer;
use smix_capsule::device_fence::Refused;
use smix_capsule::holder_gate::DownError;
use smix_capsule::runner_android::{TakenBack, ViewBehind};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;

mod later;
mod not_recorded;

fn io() -> std::io::Error {
    std::io::Error::other("no such file")
}

fn not_run() -> NoAnswer {
    NoAnswer::not_run("adb -s emulator-5998 shell pm list packages x", &io())
}

fn exited() -> NoAnswer {
    let out = std::process::Output {
        status: std::process::ExitStatus::from_raw(1 << 8),
        stdout: Vec::new(),
        stderr: b"error: device offline".to_vec(),
    };
    NoAnswer::exited("adb -s emulator-5998 shell am force-stop x", &out)
}

fn app(e: AppUnsettled) -> AndroidUpError {
    AndroidUpError::App(e)
}

fn name() -> String {
    "com.example.app".into()
}

fn serial() -> String {
    "emulator-5998".into()
}

fn apk(e: ApkError) -> AndroidUpError {
    AndroidUpError::Apk(e)
}

fn built(e: BuildError) -> AndroidUpError {
    apk(ApkError::Build(e))
}

/// Every place of the list of origins that is not driven through the
/// binary, with the error value it builds and whose failure it is; a few
/// driven ones beside them where the type has a branch the drive does not
/// take.
fn cases() -> Vec<(&'static str, AndroidUpError, bool, Cause)> {
    use AndroidUpError as E;
    let mut cases = vec![
        (
            "did_not_start",
            E::Adb("adb at adb did not finish".into()),
            true,
            Cause::Host,
        ),
        (
            "device_present",
            E::ListNotRead {
                serial: serial(),
                error: smix_adb::AdbError::TimedOut {
                    subcommand: "devices -l".into(),
                    serial: None,
                    after: smix_adb::bounded::SERVER_BOUND,
                },
            },
            true,
            Cause::Host,
        ),
        (
            "PortShared",
            E::PortShared("port 28080 is recorded for another".into()),
            true,
            Cause::Host,
        ),
        (
            "NoLedgerHome",
            E::Fenced(Refused::NoLedgerHome("no HOME".into())),
            true,
            Cause::Host,
        ),
        (
            "machine_leases",
            E::NoLedgers("no HOME".into()),
            true,
            Cause::Host,
        ),
        (
            "Foreign",
            E::Held(DownError::refused(Some("emulator-6554"), "pid 7 holds it")),
            true,
            Cause::Host,
        ),
        (
            "Unreadable",
            E::Held(DownError::refused(None, "unreadable")),
            true,
            Cause::Host,
        ),
        (
            "not marked",
            apk(ApkError::NotMarked {
                apk: PathBuf::from("a.apk"),
                error: io(),
            }),
            true,
            Cause::Host,
        ),
        (
            "no machine directory",
            apk(ApkError::NoMachineDir),
            true,
            Cause::Host,
        ),
        (
            "sources",
            apk(ApkError::Sources {
                machine: PathBuf::from("m"),
                error: smix_runner_sources::ExtractError::Io {
                    context: "write".into(),
                    source: io(),
                },
            }),
            true,
            Cause::Host,
        ),
        (
            "lock not opened",
            apk(ApkError::LockNotOpened {
                path: PathBuf::from("l"),
                error: io(),
            }),
            true,
            Cause::Host,
        ),
        (
            "lock not waited",
            apk(ApkError::LockNotWaited {
                path: PathBuf::from("l"),
                error: io(),
            }),
            true,
            Cause::Host,
        ),
        (
            "no sdk",
            built(BuildError::NoSdk { looked: Vec::new() }),
            true,
            Cause::Host,
        ),
        (
            "gradle failed",
            built(BuildError::Failed {
                tree: PathBuf::from("t"),
                tail: "BUILD FAILED".into(),
                stderr: String::new(),
            }),
            true,
            Cause::Unknown,
        ),
        (
            "installed, adb not run",
            app(AppUnsettled::InstalledUnread(not_run())),
            true,
            Cause::Host,
        ),
        (
            "installed, adb exited",
            app(AppUnsettled::InstalledUnread(exited())),
            true,
            Cause::Unknown,
        ),
        (
            "not installed",
            app(AppUnsettled::NotInstalled {
                name: name(),
                serial: serial(),
                readings: None,
            }),
            true,
            Cause::Flow,
        ),
        (
            "launcher lookup, adb not found",
            app(AppUnsettled::LauncherUnread(
                smix_adb::AdbError::BinaryNotFound,
            )),
            true,
            Cause::Host,
        ),
        (
            "launcher lookup, adb exited",
            app(AppUnsettled::LauncherUnread(
                smix_adb::AdbError::NonZeroExit {
                    subcommand: "shell cmd package".into(),
                    serial: Some(serial()),
                    code: 1,
                    stderr: "error".into(),
                },
            )),
            true,
            Cause::Unknown,
        ),
        (
            "user locked",
            app(AppUnsettled::UserLocked {
                serial: serial(),
                name: name(),
            }),
            true,
            Cause::Device,
        ),
        (
            "lock unread",
            app(AppUnsettled::LockUnread(
                smix_simctl::DeviceControlError::LockUnread {
                    bundle_id: name(),
                    udid: serial(),
                    readings: "lock_settings: nothing".into(),
                },
            )),
            true,
            Cause::Device,
        ),
        (
            "no launcher",
            app(AppUnsettled::NoLauncher {
                name: name(),
                serial: serial(),
                readings: "pm: no launcher".into(),
            }),
            true,
            Cause::App,
        ),
        (
            "starting",
            app(AppUnsettled::Starting(
                smix_simctl::DeviceControlError::DeviceStarting {
                    bundle_id: name(),
                    udid: serial(),
                    readings: "pm: not ready".into(),
                },
            )),
            true,
            Cause::Device,
        ),
        (
            "force-stop, adb not run",
            app(AppUnsettled::NotStopped(not_run())),
            true,
            Cause::Host,
        ),
        (
            "force-stop, adb exited",
            app(AppUnsettled::NotStopped(exited())),
            true,
            Cause::Unknown,
        ),
        (
            "window still listed",
            app(AppUnsettled::WindowStayed {
                name: name(),
                secs: 20,
            }),
            true,
            Cause::Smix,
        ),
        (
            "am start not run",
            app(AppUnsettled::NotStarted(LaunchError::NotRun {
                component: "a/b".into(),
                error: io(),
            })),
            true,
            Cause::Host,
        ),
        (
            "am start silent",
            app(AppUnsettled::NotStarted(LaunchError::TimedOut {
                component: "a/b".into(),
                after: std::time::Duration::from_secs(60),
            })),
            true,
            Cause::Host,
        ),
        (
            "am start refused",
            app(AppUnsettled::NotStarted(LaunchError::Refused {
                component: "a/b".into(),
                detail: "Error: Activity not started".into(),
            })),
            true,
            Cause::Unknown,
        ),
        (
            "another app in front",
            app(AppUnsettled::OtherInFront {
                name: name(),
                was: None,
            }),
            true,
            Cause::App,
        ),
        (
            "not in front",
            app(AppUnsettled::NotInFront {
                name: name(),
                secs: 20,
                now: Some("x".into()),
            }),
            true,
            Cause::App,
        ),
    ];
    cases.extend(later::cases());
    cases.extend(not_recorded::cases());
    cases
}

#[test]
fn every_failed_android_bring_up_is_judged() {
    // every wrong place is named at once, not only the first
    let mut judged = 0;
    let mut wrong = Vec::new();
    for (place, e, registered, cause) in cases() {
        let said = e.to_string();
        let error = not_up(e, registered);
        if error.whose() != cause {
            wrong.push(format!("{place}: {:?}, not {cause:?}", error.whose()));
        }
        assert_eq!(error.to_string(), said, "{place}: the sentence changed");
        judged += 1;
    }
    assert_eq!(wrong, Vec::<String>::new(), "{}", wrong.join("\n"));
    assert_eq!(judged, 63);
}
