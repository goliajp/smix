//! The rows of a failed Android `runner up` where the app named with
//! `--app` cannot be brought in front: of a runner already answering, which
//! sees the app the device resumes, or of one just started, which relaunches
//! it. The stand-in `adb` answers the package manager, the user service,
//! `am force-stop` and `am start` as each row says.
#![cfg(unix)]

use std::process::Output;

use super::a_failed_android_runner_up_says_whose_it_is::{a_current_apk, claimed, driven};
use super::a_failed_android_runner_up_says_whose_it_is_answering::{
    ANOTHER_APP, a_runner, screen, up_more,
};
use super::a_runner_failure_says_whose_it_is::Row;

const INSTALLED: &str = "*pm\\ list\\ packages*) echo package:com.example.app;;";
const NO_RESOLVED: &str = "*resolve-activity*) echo 'No activity found';;";
const RESOLVED: &str = "*resolve-activity*) echo com.example.app/.Main;;";

/// `runner up --app com.example.app` against a runner already answering
/// with another app in front, the stand-in adb answering `arms` first.
fn bring_forward(tag: &str, arms: &[&str]) -> Output {
    let arms = format!(
        "*dumpsys\\ activity\\ activities*) echo '  ResumedActivity: ActivityRecord{{1 u0 com.example.other/.Main t1}}';;\n{}\n{}",
        arms.join("\n"),
        screen("  mWakefulness=Awake", "  isKeyguardShowing=false")
    );
    let host = claimed(tag, &arms);
    a_current_apk(&host);
    let port = a_runner(ANOTHER_APP, None);
    up_more(&host, &port, &["--app", "com.example.app"])
}

/// The runner's windows when the app named is the one in front.
const THE_APP: &str =
    r#"[{"package":"com.example.app","type":1,"rootReadable":true,"focused":true}]"#;

/// `runner up --app com.example.app` whose runner, once started, sees
/// `windows` while the device resumes `resumed`, so the app is relaunched;
/// the stand-in adb answers `arms` first.
fn relaunched(tag: &str, windows: &'static str, resumed: &str, arms: &[&str]) -> Output {
    let arms = format!(
        "*dumpsys\\ activity\\ activities*) echo '  ResumedActivity: ActivityRecord{{1 u0 {resumed}/.Main t1}}';;\n{}\n\
         *am\\ instrument*) echo $$ >> \"$0.pids\"; exec sleep 300;;\n{}",
        arms.join("\n"),
        screen("  mWakefulness=Awake", "  isKeyguardShowing=false")
    );
    let host = claimed(tag, &arms);
    a_current_apk(&host);
    let started = host.dir.path().join("sdk/platform-tools/adb.pids");
    let port = a_runner(windows, Some(started));
    up_more(&host, &port, &["--app", "com.example.app"])
}

fn the_app_is_not_stopped_for_the_relaunch() -> Output {
    let arms = [
        INSTALLED,
        RESOLVED,
        "*am\\ force-stop\\ com.example.app*) echo 'force-stop refused here' >&2; exit 1;;",
    ];
    relaunched(
        "up-app-not-stopped",
        ANOTHER_APP,
        "com.example.other",
        &arms,
    )
}

fn the_stopped_app_s_window_stays() -> Output {
    let arms = [
        INSTALLED,
        RESOLVED,
        "*am\\ force-stop\\ com.example.app*) ;;",
    ];
    relaunched("up-app-window-stays", THE_APP, "com.example.app", &arms)
}

fn the_package_list_does_not_answer() -> Output {
    let arms = ["*pm\\ list\\ packages*) echo 'pm list refused here' >&2; exit 1;;"];
    bring_forward("up-app-pm-exited", &arms)
}

fn the_package_table_does_not_answer() -> Output {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) ;;",
        "*dumpsys\\ package*) echo 'package table refused here' >&2; exit 1;;",
    ];
    bring_forward("up-app-lookup-exited", &arms)
}

fn the_user_is_locked() -> Output {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) echo 'Started users state: [0=RUNNING_LOCKED]';;",
        "*getprop\\ sys.boot_completed*) echo 1;;",
    ];
    bring_forward("up-app-user-locked", &arms)
}

fn the_app_has_no_launcher() -> Output {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) ;;",
        "*dumpsys\\ package*) echo '  Package [com.example.app] (abc):';;",
    ];
    bring_forward("up-app-no-launcher", &arms)
}

fn the_app_is_gone_by_the_lookup() -> Output {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) ;;",
        "*dumpsys\\ package*) echo 'Unable to find package: com.example.app';;",
    ];
    bring_forward("up-app-gone", &arms)
}

fn the_package_manager_is_starting() -> Output {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) ;;",
        "*dumpsys\\ package*) ;;",
    ];
    bring_forward("up-app-starting", &arms)
}

fn am_start_refuses() -> Output {
    let arms = [
        INSTALLED,
        RESOLVED,
        "*am\\ start*) echo 'Error: am start refused here';;",
    ];
    bring_forward("up-app-start-refused", &arms)
}

fn the_app_never_comes_in_front() -> Output {
    let arms = [INSTALLED, RESOLVED, "*am\\ start*) echo Starting;;"];
    bring_forward("up-app-not-in-front", &arms)
}

const ROWS: [Row; 10] = [
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (installed, adb exited)",
        fails: "pm list packages ends in failure",
        cause: "unknown",
        says: "pm list refused here",
        drive: the_package_list_does_not_answer,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (launcher lookup, adb exited)",
        fails: "dumpsys package ends in failure while the launcher is looked up",
        cause: "unknown",
        says: "package table refused here",
        drive: the_package_table_does_not_answer,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (user locked)",
        fails: "the device's user is locked since it booted",
        cause: "device",
        says: "emulator-5998 is locked — its PIN has not been entered since it booted",
        drive: the_user_is_locked,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (no launcher activity)",
        fails: "the package manager describes the app and no launcher",
        cause: "app",
        says: "com.example.app is installed on emulator-5998 and has no launcher activity",
        drive: the_app_has_no_launcher,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (uninstalled after the check)",
        fails: "the package manager no longer has the app when the launcher is looked up",
        cause: "flow",
        says: "com.example.app is not installed on emulator-5998",
        drive: the_app_is_gone_by_the_lookup,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (device starting)",
        fails: "the package manager answers nothing about the app",
        cause: "device",
        says: "dumpsys package com.example.app",
        drive: the_package_manager_is_starting,
    },
    Row {
        origin: "smix-adb launch.rs:start_launcher_activity (am start refused)",
        fails: "am start answers with an error",
        cause: "unknown",
        says: "am start refused here",
        drive: am_start_refuses,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:await_in_front",
        fails: "the app was started and another stays resumed",
        cause: "app",
        says: "com.example.app was started and is not the resumed activity 20s later — com.example.other is",
        drive: the_app_never_comes_in_front,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (force-stop, adb exited)",
        fails: "am force-stop of the app before its relaunch ends in failure",
        cause: "unknown",
        says: "force-stop refused here",
        drive: the_app_is_not_stopped_for_the_relaunch,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (window still listed)",
        fails: "the app was stopped for its relaunch and the runner still lists its window",
        cause: "smix",
        says: "com.example.app was stopped and its window was still listed 20s later",
        drive: the_stopped_app_s_window_stays,
    },
];

#[test]
fn a_failed_android_runner_up_says_whose_failure_it_is_where_the_app_named_is_not_brought_in_front()
{
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 10);
}

/// The place and cause of each row, for the list of every place.
pub(super) fn origins() -> Vec<(&'static str, &'static str)> {
    ROWS.iter().map(|r| (r.origin, r.cause)).collect()
}
