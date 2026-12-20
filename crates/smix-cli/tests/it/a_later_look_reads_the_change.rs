//! Commands whose read-back reads again, driven with a device that holds
//! the old state at the first look and the asked state at the second.

use super::a_device_change_is_read_back::{APP, Host, listed, read_back};
use super::a_host_change_is_read_where_it_was_made::adb_answering_pidof;
use super::a_push_or_an_opened_notification_is_read_back::{TITLE, once_touched, shade_row};
use super::a_read_back_looks_until_the_bound::{changing_after, count, took_the_bound};
use super::a_read_back_says_how_long_it_looked::Looked;
use super::a_scope_is_taken_in_turn::smix;
use super::an_act_is_read_back::{android_runner, android_screen, ok};
use super::every_command_answers_in_json::EMULATOR;
use super::host_state_is_read_back::{
    a_process_that_has_ended, a_workspace, result_with, verified,
};
use super::plain_runner::Asked;
use serde_json::{Value, json};
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use std::time::{Duration, Instant};

/// `runner down` of a recorded Android runner whose process `pidof` finds
/// on its first `looks_alive` looks: the result, how long the command
/// took, and how often `pidof` was asked.
fn android_runner_down(tag: &str, looks_alive: u32) -> (Value, Duration, u32) {
    let (m, port) = a_workspace(tag);
    let counter = m.join("looks");
    let pidof = changing_after(
        &counter.display().to_string(),
        looks_alive,
        "echo 4242",
        "exit 1",
    );
    let (path, sdk) = adb_answering_pidof(&m, &pidof);
    let leases = LeaseDir::at(m.join("leases"));
    let ended = a_process_that_has_ended();
    smix_lease::store::add_resource(
        &leases,
        EMULATOR,
        Resource::AndroidRunner {
            port: port.port(),
            serial: EMULATOR.into(),
            proc: ended.clone(),
            bundle: None,
        },
    )
    .expect("record a runner");
    smix_lease::store::set_holder(&leases, EMULATOR, ended).expect("name its holder");
    let mut c = smix(&m, &["runner", "down", "--device", EMULATOR]);
    c.env("PATH", &path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env("HOME", &m)
        .current_dir(&m);
    let began = Instant::now();
    let said = result_with(c, "runner down", &[]);
    let took = began.elapsed();
    let looks = std::fs::read_to_string(&counter)
        .expect("pidof was asked")
        .trim()
        .parse()
        .expect("a count");
    std::fs::remove_dir_all(&m).unwrap();
    (said, took, looks)
}

#[test]
fn a_runner_s_process_still_on_the_device_at_the_first_look_is_looked_for_again() {
    let (said, _, looks) = android_runner_down("runner-leaving", 1);
    verified(&said);
    assert_eq!(said["after"]["running"], false, "{said}");
    assert_eq!(looks, 2, "looks for the process: {said}");
}

#[test]
fn a_runner_still_running_reads_the_same_at_its_last_two_looks() {
    let (said, took, looks) = android_runner_down("runner-staying", u32::MAX);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["after"]["running"], true, "{said}");
    let why = said["why"].as_str().expect("a reason");
    assert!(why.contains("is still running"), "{said}");
    took_the_bound(&said, took);
    assert!(looks > 1, "it looked once: {said}");
    assert_eq!(said["readOutcome"], "differs", "{said}");
}

/// `sim notification tap` of a notification that leaves the list when it
/// is touched, on an emulator whose `dumpsys activity` answers with the
/// shell line `front`.
pub(super) fn tapped_on_android(front: &str) -> (Host, Value, Asked) {
    tapped_on_android_as(front, Looked::ByVerb)
}

/// [`tapped_on_android`], with `lookedMs` checked as `looked` says.
pub(super) fn tapped_on_android_as(front: &str, looked: Looked) -> (Host, Value, Asked) {
    let (host, port, asked) = notification_on_android(front, 0);
    let port = port.to_string();
    let mut line = NOTIFICATION_TAP.to_vec();
    line.extend(["--runner-port", &port]);
    let said = super::read_back_results::said_as(&host, &line, looked);
    (host, said, asked)
}

/// `sim notification tap` on the emulator below, the runner's port aside.
pub(super) const NOTIFICATION_TAP: [&str; 9] = [
    "sim",
    "notification",
    "tap",
    "--device",
    EMULATOR,
    "--app",
    APP,
    "--title",
    TITLE,
];

/// An emulator and its runner for `sim notification tap`: the app's
/// notification is posted from the list read `absent_looks + 1` on and
/// leaves it when it is touched; `host.at("before")` counts every read of
/// the list before the touch, and `host.at("again")` those of them made
/// after a read had already found it.
pub(super) fn notification_on_android(front: &str, absent_looks: u32) -> (Host, u16, Asked) {
    let host = Host::new("notification-android");
    let before = host.at("before");
    let found = host.at("found");
    let again = host.at("again");
    let posted = host.at("posted.txt");
    std::fs::write(
        &posted,
        format!(
            "  Notification List:\n    NotificationRecord(0x01: pkg={APP} user=UserHandle{{0}} id=7)\n      \
             flags=AUTO_CANCEL\n      key=0|{APP}|7|null|10500\n      notification=\n            \
             extras={{\n                android.title=String ({TITLE})\n                \
             android.text=String (It is on its way)\n            }}\n      \
             mCreationTimeMs=1795471390164\n"
        ),
    )
    .expect("the temp dir is writable");
    let touched = host.at("touched");
    host.adb(&format!(
        "{}\n\
         *dumpsys\\ notification*) if [ -e '{touched}' ]; then echo '  Notification List:'; \
         else n=$(cat '{before}' 2>/dev/null || echo 0); echo $((n + 1)) > '{before}'; \
         if [ -e '{found}' ]; then m=$(cat '{again}' 2>/dev/null || echo 0); \
         echo $((m + 1)) > '{again}'; cat '{posted}'; \
         elif [ \"$n\" -lt {absent_looks} ]; then echo '  Notification List:'; \
         else : > '{found}'; cat '{posted}'; fi; fi; exit 0;;\n\
         *dumpsys\\ window*) echo '  mCurrentFocus=Window{{1a2b3c u0 NotificationShade}}'; \
         echo '  isKeyguardShowing=false'; exit 0;;\n\
         *dumpsys\\ power*) echo '  mWakefulness=Awake'; exit 0;;\n\
         *pidof*) echo 4242; exit 0;;\n\
         *dumpsys\\ activity*) {front};;",
        listed()
    ));
    let (port, asked) = android_runner(&[
        ("/tree", android_screen(json!([shade_row()]))),
        // held, so the touch is marked before smix reads the list again
        (
            "/tap-at-norm-coord",
            ok().held_for(std::time::Duration::from_millis(300)),
        ),
    ]);
    once_touched(&asked, move || {
        std::fs::write(&touched, b"").expect("the temp dir is writable");
    });
    (host, port, asked)
}

#[test]
fn an_app_that_comes_in_front_a_moment_after_its_notification_left_is_read_again() {
    let resumed = |package: &str| {
        format!(
            "echo '    ResumedActivity: ActivityRecord{{27c287f u0 {package}/.Main t12}}'; exit 0"
        )
    };
    let dir = tempfile::tempdir().expect("a directory for the count of looks");
    let counter = dir.path().join("looks");
    let front = changing_after(
        &counter.display().to_string(),
        1,
        &resumed("com.example.other"),
        &resumed(APP),
    );
    let (host, said, _) = tapped_on_android(&front);
    read_back(&said, Ok(()));
    assert_eq!(said["after"]["front"], APP, "{said}");
    let asked = host.asked();
    // the look that read the other app, then the app until it had stayed:
    // six looks when a look takes no time, fewer the longer adb takes
    let looks = count(&asked, "dumpsys activity");
    assert!((3..=7).contains(&looks), "{looks} looks: {asked:?}");
}
