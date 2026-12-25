//! What `launch` says it read when the package manager's answers decide
//! the failure: an app without a launcher, a package manager that did not
//! answer, and a package it does not have each carry every query's answer,
//! so a reader can tell a system still starting from an app that has no
//! launcher.
#![cfg(unix)]

use super::a_device_still_starting_tests::{RESOLVE, launch};
use super::*;

const NO_ACTIVITY: &str = "echo 'No activity found'";
const UNLOCKED: &str = "echo '  Started users state: [0=RUNNING_UNLOCKED]'";
const PACKAGE: &str = "dumpsys package example.app";
const DEAD_OBJECT: &str =
    "Error dumping service info: (Status(-32, EX_TRANSACTION_FAILED): 'DEAD_OBJECT') package";

/// The first two readings every case here shares.
fn resolve_and_user(exit_said: &str) -> String {
    format!(
        "`{RESOLVE}` answered {exit_said}\"No activity found\"; `dumpsys user` answered \
         {exit_said}\"Started users state: [0=RUNNING_UNLOCKED]\""
    )
}

#[tokio::test]
async fn an_app_without_a_launcher_in_a_full_answer_says_the_table_it_was_read_from() {
    let dump = "echo 'Activity Resolver Table:'; echo '  Non-Data Actions:'; \
                echo '      android.intent.action.VIEW:'; \
                echo '        5aa0011 example.app/.Links filter 1100aa0'; echo; echo 'Packages:'; \
                echo '  Package [example.app] (fb0956):'; echo '    userId=10190'";
    let error = launch(&[
        (RESOLVE, NO_ACTIVITY),
        ("dumpsys user", UNLOCKED),
        (PACKAGE, dump),
    ])
    .await;
    assert!(
        matches!(error, DeviceControlError::NoLauncher { .. }),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        format!(
            "example.app on emulator-6554 has no MAIN activity in LAUNCHER or LEANBACK_LAUNCHER \
             — name the one to start with `activity:` in the flow's apps config. What was read: \
             {}; `{PACKAGE}` answered exit 0 with 8 lines on stdout, among them \
             \"Package [example.app] (fb0956):\"; its \"Activity Resolver Table:\" section, 3 \
             lines: \"Non-Data Actions:\" / \"android.intent.action.VIEW:\" / \
             \"5aa0011 example.app/.Links filter 1100aa0\"; on stderr nothing",
            resolve_and_user("exit 0 with ")
        )
    );
    let failure = crate::simctl_to_failure(error);
    assert_eq!(
        (failure.code, failure.cause),
        (
            smix_error::FailureCode::AppNotRunning,
            smix_error::Cause::App
        )
    );
}

#[tokio::test]
async fn a_dump_cut_short_with_dead_object_is_not_said_to_show_no_launcher() {
    let dump = format!(
        "echo 'Packages:'; echo '  Package [example.app] (fb0956):'; echo \"{DEAD_OBJECT}\" >&2"
    );
    let error = launch(&[
        (RESOLVE, NO_ACTIVITY),
        ("dumpsys user", UNLOCKED),
        (PACKAGE, &dump),
        (
            "pm list packages",
            "echo package:android; echo package:example.app",
        ),
    ])
    .await;
    assert!(
        matches!(error, DeviceControlError::LauncherTableAbsent { .. }),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        format!(
            "example.app on emulator-6554 was described by the package manager in a dump with \
             no `Activity Resolver Table:` section, so whether it has a MAIN activity in \
             LAUNCHER or LEANBACK_LAUNCHER was not read. Run the command again; if the section \
             stays absent, name the activity to start with `activity:` in the flow's apps \
             config. What was read: {}; `{PACKAGE}` answered exit 0 with 2 lines on stdout, among them \
             \"Package [example.app] (fb0956):\"; no \"Activity Resolver Table:\" section; on \
             stderr 1 line: {DEAD_OBJECT:?}; `pm list packages` answered exit 0 with 2 packages, \
             \"example.app\" among them",
            resolve_and_user("exit 0 with ")
        )
    );
    // whose failure it is was not read: an app with no activities and a
    // cut-short answer give the same dump
    let failure = crate::simctl_to_failure(error);
    assert_eq!(
        (failure.code, failure.cause),
        (
            smix_error::FailureCode::AppNotRunning,
            smix_error::Cause::Unknown
        )
    );
}

/// A package a restart lost is still described, and is in no list.
#[tokio::test]
async fn a_package_described_and_in_no_list_is_not_installed() {
    let error = launch(&[
        (RESOLVE, NO_ACTIVITY),
        ("dumpsys user", UNLOCKED),
        (PACKAGE, "echo '  Package [example.app] (fb0956):'"),
        ("pm list packages", "echo package:android"),
    ])
    .await;
    assert!(
        matches!(error, DeviceControlError::AppNotInstalled { .. }),
        "{error:?}"
    );
    let said = error.to_string();
    assert!(
        said.starts_with("app example.app is not installed on emulator-6554")
            && said.ends_with(
                "`pm list packages` answered exit 0 with 1 packages, \"example.app\" not among them"
            ),
        "{said}"
    );
}

#[tokio::test]
async fn a_package_manager_that_answered_dead_object_and_nothing_else_is_a_device_still_starting() {
    let dump = format!("echo \"{DEAD_OBJECT}\" >&2");
    let error = launch(&[
        (RESOLVE, NO_ACTIVITY),
        ("dumpsys user", UNLOCKED),
        (PACKAGE, &dump),
    ])
    .await;
    assert!(
        matches!(error, DeviceControlError::DeviceStarting { .. }),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        format!(
            "emulator-6554 has not finished starting, so how example.app is started could not be \
             read: {}; `{PACKAGE}` answered {DEAD_OBJECT:?}. These answers come from a device \
             still booting or from one whose system is restarting; which of the two was not \
             read. Run the command again once it has booted; `smix sim boot \
             --device emulator-6554` waits for an emulator adb lists",
            resolve_and_user("")
        )
    );
}

#[tokio::test]
async fn a_package_the_manager_does_not_know_says_the_line_it_was_read_from() {
    let dump = "echo 'Unable to find package: example.app'";
    let error = launch(&[
        (RESOLVE, NO_ACTIVITY),
        ("dumpsys user", UNLOCKED),
        (PACKAGE, dump),
    ])
    .await;
    assert!(
        matches!(error, DeviceControlError::AppNotInstalled { .. }),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        format!(
            "app example.app is not installed on emulator-6554 — install it (`smix sim install \
             --device <device> /path/to/YourApp.app`) or check the flow's `appId:` matches what \
             is actually installed. What was read: {}; `{PACKAGE}` answered exit 0 with 1 line on \
             stdout, among them \"Unable to find package: example.app\"; no \"Activity Resolver \
             Table:\" section; on stderr nothing",
            resolve_and_user("exit 0 with ")
        )
    );
}
