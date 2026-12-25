//! The rows of a failed Android `runner up` where the app named with
//! `--app` cannot be brought in front: of a runner already answering, which
//! sees the app the device resumes, or of one just started, which relaunches
//! it. The stand-in `adb` answers the package manager, the user service,
//! `am force-stop` and `am start` as each row says.
#![cfg(unix)]

use super::a_failed_android_runner_up_says_whose_it_is::{a_current_apk, claimed};
use super::a_failed_android_runner_up_says_whose_it_is_answering::{
    ANOTHER_APP, a_runner, screen, up_more,
};
use super::a_failed_android_runner_up_sentences::{self as sentence, Row, Said, driven};
use super::every_command_answers_in_json::EMULATOR;

const INSTALLED: &str = "*pm\\ list\\ packages*) echo package:com.example.app;;";
const NO_RESOLVED: &str = "*resolve-activity*) echo 'No activity found';;";
const RESOLVED: &str = "*resolve-activity*) echo com.example.app/.Main;;";

/// `runner up --app com.example.app` against a runner already answering
/// with another app in front, the stand-in adb answering `arms` first,
/// which says `says`.
fn bring_forward(tag: &str, arms: &[&str], says: String) -> Said {
    let arms = format!(
        "*dumpsys\\ activity\\ activities*) echo '  ResumedActivity: ActivityRecord{{1 u0 com.example.other/.Main t1}}';;\n{}\n{}",
        arms.join("\n"),
        screen("  mWakefulness=Awake", "  isKeyguardShowing=false")
    );
    let host = claimed(tag, &arms);
    a_current_apk(&host);
    let port = a_runner(ANOTHER_APP, None);
    let out = up_more(&host, &port, &["--app", "com.example.app"]);
    Said { out, says }
}

/// `runner up --app com.example.app` whose runner, once started, sees
/// `windows` while the device resumes `resumed`, so the app is relaunched;
/// the stand-in adb answers `arms` first; `says` is what it says before
/// what it took back.
fn relaunched(tag: &str, windows: &'static str, resumed: &str, arms: &[&str], says: &str) -> Said {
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
    let out = up_more(&host, &port, &["--app", "com.example.app"]);
    let says = format!("{says}{}", sentence::taken_back(&port));
    Said { out, says }
}

fn the_app_is_not_stopped_for_the_relaunch() -> Said {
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
        &sentence::not_stopped("com.example.app", "force-stop refused here"),
    )
}

fn the_package_list_does_not_answer() -> Said {
    let arms = ["*pm\\ list\\ packages*) echo 'pm list refused here' >&2; exit 1;;"];
    let says = "`pm list packages com.example.app` exited exit status: 1: pm list refused here";
    bring_forward("up-app-pm-exited", &arms, says.to_string())
}

fn the_package_table_does_not_answer() -> Said {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) ;;",
        "*dumpsys\\ package*) echo 'package table refused here' >&2; exit 1;;",
    ];
    let says = "adb shell dumpsys package com.example.app exited 1: package table refused here\n";
    bring_forward("up-app-lookup-exited", &arms, says.to_string())
}

fn the_user_is_locked() -> Said {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) echo 'Started users state: [0=RUNNING_LOCKED]';;",
        "*getprop\\ sys.boot_completed*) echo 1;;",
        "*dumpsys\\ lock_settings*) echo 'CredentialType: PIN';;",
    ];
    let says = format!(
        "{EMULATOR} is locked — its PIN has not been entered since it booted, and \
         com.example.app cannot start until it is"
    );
    bring_forward("up-app-user-locked", &arms, says)
}

fn whether_the_locked_user_has_a_credential_is_not_read() -> Said {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) echo 'Started users state: [0=RUNNING_LOCKED]';;",
        "*getprop\\ sys.boot_completed*) echo 1;;",
        "*dumpsys\\ lock_settings*) ;;",
    ];
    let says = format!(
        "how com.example.app is started on {EMULATOR} could not be read, because the device's \
         user is not unlocked yet. A device without a PIN, pattern or password unlocks its \
         user by itself while it finishes starting, and one with a credential waits for it; \
         whether one is set was not read: `cmd package resolve-activity --brief -c \
         android.intent.category.LAUNCHER com.example.app` answered \"No activity found\"; \
         `dumpsys user` answered \"Started users state: [0=RUNNING_LOCKED]\"; `getprop \
         sys.boot_completed` answered \"1\"; `dumpsys lock_settings` answered nothing. Run the \
         command again; if it stays so, look at the screen for a lock screen"
    );
    bring_forward("up-app-lock-unread", &arms, says)
}

fn the_app_has_no_launcher() -> Said {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) ;;",
        "*dumpsys\\ package*) echo 'Activity Resolver Table:'; echo '  Non-Data Actions:'; \
         echo '        1 com.example.app/.Links filter 2'; echo 'Packages:'; \
         echo '  Package [com.example.app] (abc):';;",
    ];
    let says = format!(
        "com.example.app is installed on {EMULATOR} and has no launcher activity to start. \
         What was read: `cmd package resolve-activity --brief -c android.intent.category.LAUNCHER \
         com.example.app` answered exit 0 with \"No activity found\"; `dumpsys user` answered \
         exit 0 with nothing; `dumpsys package com.example.app` answered exit 0 with 5 lines on \
         stdout, among them \"Package [com.example.app] (abc):\"; its \"Activity Resolver Table:\" \
         section, 2 lines: \"Non-Data Actions:\" / \"1 com.example.app/.Links filter 2\"; on \
         stderr nothing"
    );
    bring_forward("up-app-no-launcher", &arms, says)
}

fn the_app_is_described_without_an_activity_table() -> Said {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) ;;",
        "*dumpsys\\ package*) echo '  Package [com.example.app] (abc):';;",
    ];
    let says = format!(
        "com.example.app is installed on {EMULATOR}, and the package manager described it in a \
         dump with no `Activity Resolver Table:` section, so whether it has a launcher activity \
         to start was not read. What was read: `cmd package resolve-activity --brief -c \
         android.intent.category.LAUNCHER com.example.app` answered exit 0 with \"No activity \
         found\"; `dumpsys user` answered exit 0 with nothing; `dumpsys package com.example.app` \
         answered exit 0 with 1 line on stdout, among them \"Package [com.example.app] (abc):\"; \
         no \"Activity Resolver Table:\" section; on stderr nothing; `pm list packages` answered \
         exit 0 with 1 packages, \"com.example.app\" among them"
    );
    bring_forward("up-app-no-activity-table", &arms, says)
}

fn the_app_is_gone_by_the_lookup() -> Said {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) ;;",
        "*dumpsys\\ package*) echo 'Unable to find package: com.example.app';;",
    ];
    let says = format!(
        "{} What was read: `cmd package resolve-activity --brief -c \
         android.intent.category.LAUNCHER com.example.app` answered exit 0 with \"No activity \
         found\"; `dumpsys user` answered exit 0 with nothing; `dumpsys package com.example.app` \
         answered exit 0 with 1 line on stdout, among them \"Unable to find package: \
         com.example.app\"; no \"Activity Resolver Table:\" section; on stderr nothing",
        sentence::not_installed()
    );
    bring_forward("up-app-gone", &arms, says)
}

fn the_package_manager_is_starting() -> Said {
    let arms = [
        INSTALLED,
        NO_RESOLVED,
        "*dumpsys\\ user*) ;;",
        "*dumpsys\\ package*) ;;",
    ];
    let says = format!(
        "{EMULATOR} has not finished starting, so how com.example.app is started could not be \
         read: `cmd package resolve-activity --brief -c android.intent.category.LAUNCHER \
         com.example.app` answered \"No activity found\"; `dumpsys user` answered nothing; \
         `dumpsys package com.example.app` answered nothing. These answers come from a device \
         still booting or from one whose system is restarting; which of the two was not read. \
         Run the command again once it has booted; `smix sim boot \
         --device {EMULATOR}` waits for an emulator adb lists"
    );
    bring_forward("up-app-starting", &arms, says)
}

fn am_start_refuses() -> Said {
    let arms = [
        INSTALLED,
        RESOLVED,
        "*am\\ start*) echo 'Error: am start refused here';;",
    ];
    let says = "am start com.example.app/.Main was refused: Error: am start refused here";
    bring_forward("up-app-start-refused", &arms, says.to_string())
}

const ROWS: [Row; 10] = [
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (installed, adb exited)",
        fails: "pm list packages ends in failure",
        cause: "unknown",
        drive: the_package_list_does_not_answer,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (launcher lookup, adb exited)",
        fails: "dumpsys package ends in failure while the launcher is looked up",
        cause: "unknown",
        drive: the_package_table_does_not_answer,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (user locked)",
        fails: "the device's user is locked since it booted",
        cause: "device",
        drive: the_user_is_locked,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (lock unread)",
        fails: "the device's user is locked and whether a credential is set is not read",
        cause: "device",
        drive: whether_the_locked_user_has_a_credential_is_not_read,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (no launcher activity)",
        fails: "the package manager describes the app and no launcher",
        cause: "app",
        drive: the_app_has_no_launcher,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (no activity table)",
        fails: "the package manager describes the app in a dump without its activity table",
        cause: "unknown",
        drive: the_app_is_described_without_an_activity_table,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (uninstalled after the check)",
        fails: "the package manager no longer has the app when the launcher is looked up",
        cause: "flow",
        drive: the_app_is_gone_by_the_lookup,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (device starting)",
        fails: "the package manager answers nothing about the app",
        cause: "device",
        drive: the_package_manager_is_starting,
    },
    Row {
        origin: "smix-adb launch.rs:start_launcher_activity (am start refused)",
        fails: "am start answers with an error",
        cause: "unknown",
        drive: am_start_refuses,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (force-stop, adb exited)",
        fails: "am force-stop of the app before its relaunch ends in failure",
        cause: "unknown",
        drive: the_app_is_not_stopped_for_the_relaunch,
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
