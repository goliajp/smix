//! An Android app whose applicationId differs from its namespace starts the
//! class its launcher names.
//!
//! Such an app's launcher class lies outside its package, and the package
//! manager names it in full: `com.example.cpplus/com.example.nativeapp.Main`.
//! A dot put in front of that full name, or a class shortened by the
//! namespace, makes Android look it up under the applicationId, where no such
//! class exists. `sim launch` and `runner up --app` are driven through the
//! binary with a stand-in adb that answers the resolver, or only the package
//! table, in that shape; the `-n` argument `am start` received is compared
//! whole.
#![cfg(unix)]

use super::a_device_change_is_read_back::{Host, done, listed};
use super::a_failed_android_runner_up_says_whose_it_is::{a_current_apk, claimed};
use super::a_failed_android_runner_up_says_whose_it_is_answering::{
    ANOTHER_APP, a_runner, screen, up_more,
};

const APP: &str = "com.qualcomm.insight.cpplus";
const COMPONENT: &str = "com.qualcomm.insight.cpplus/com.qualcomm.insight.nativeapp.MainActivity";

/// The resolver naming the launcher, as `cmd package resolve-activity
/// --brief` prints it: a header, then the component.
fn resolved() -> String {
    format!(
        "*resolve-activity*) echo 'priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true'; echo '{COMPONENT}';;"
    )
}

/// The resolver naming nothing and the package table naming the launcher,
/// the way a locked user's device answers.
fn from_the_table() -> String {
    format!(
        "*resolve-activity*) echo 'No activity found';;\n\
         *dumpsys\\ user*) ;;\n\
         *dumpsys\\ package*) printf '%s\\n' 'Activity Resolver Table:' '  Non-Data Actions:' \
         '      android.intent.action.MAIN:' '        42bca85 {COMPONENT} filter 637f0da' \
         '          Action: \"android.intent.action.MAIN\"' \
         '          Category: \"android.intent.category.LAUNCHER\"';;"
    )
}

/// The `-n` argument of each `am start` the stand-in adb was asked.
fn started(asked: &[String]) -> Vec<String> {
    asked
        .iter()
        .filter(|line| line.contains(" am start "))
        .map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let at = words
                .iter()
                .position(|w| *w == "-n")
                .unwrap_or_else(|| panic!("am start without -n: {line}"));
            words[at + 1].to_string()
        })
        .collect()
}

fn sim_launch_starts_the_full_class(tag: &str, lookup: &str) {
    let host = Host::new(tag);
    host.adb(&format!(
        "{lookup}\n\
         *am\\ start*) echo 'Status: ok'; echo 'LaunchState: COLD'; echo 'Complete';;\n\
         *dumpsys\\ activity\\ activities*) echo '    ResumedActivity: ActivityRecord{{27c287f u0 {COMPONENT} t12}}';;\n\
         {}",
        listed()
    ));
    done(
        &host,
        &[
            "sim",
            "launch",
            "--device",
            super::every_command_answers_in_json::EMULATOR,
            "--app",
            APP,
        ],
    );
    assert_eq!(started(&host.asked()), [COMPONENT], "{tag}");
}

#[test]
fn sim_launch_starts_the_class_the_resolver_names_in_full() {
    sim_launch_starts_the_full_class("ns-launch-resolved", &resolved());
}

#[test]
fn sim_launch_starts_the_class_the_package_table_names_in_full() {
    sim_launch_starts_the_full_class("ns-launch-table", &from_the_table());
}

/// `runner up --app` against a runner already answering with another app
/// in front, so the app is brought forward; `am start` refuses, which ends
/// the command at once with what it started in its sentence.
fn runner_up_starts_the_full_class(tag: &str, lookup: &str) {
    let arms = format!(
        "*dumpsys\\ activity\\ activities*) echo '  ResumedActivity: ActivityRecord{{1 u0 com.example.other/.Main t1}}';;\n\
         *pm\\ list\\ packages*) echo package:{APP};;\n\
         {lookup}\n\
         *am\\ start*) echo 'Error: am start refused here';;\n\
         {}",
        screen("  mWakefulness=Awake", "  isKeyguardShowing=false")
    );
    let host = claimed(tag, &arms);
    a_current_apk(&host);
    let port = a_runner(ANOTHER_APP, None);
    let out = up_more(&host, &port, &["--app", APP]);
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        printed.contains(&format!("am start {COMPONENT} was refused")),
        "{tag}: {printed}"
    );
    assert_eq!(started(&host.asked()), [COMPONENT], "{tag}");
}

#[test]
fn runner_up_starts_the_class_the_resolver_names_in_full() {
    runner_up_starts_the_full_class("ns-up-resolved", &resolved());
}

#[test]
fn runner_up_starts_the_class_the_package_table_names_in_full() {
    runner_up_starts_the_full_class("ns-up-table", &from_the_table());
}
